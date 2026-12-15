use super::{Item, MAX_BYTES, MAX_ENTRIES, safe_name};
use crate::shared::Job;
use anyhow::{Context, Result, bail, ensure};
use libloading::os::windows::{LOAD_LIBRARY_SEARCH_SYSTEM32, Library};
use std::{
    ffi::{CStr, c_char, c_void},
    io::{self, Read},
    os::windows::ffi::OsStrExt,
    path::Path,
    ptr,
};

type Handle = *mut c_void;
type Enable = unsafe extern "C" fn(Handle) -> i32;

// Signatures from libarchive's archive.h and archive_entry.h on Windows x64.
// The DLL stays loaded for the entire lifetime of the reader and its C entries.
macro_rules! api {
    ($($name:ident($($arg:ty),*) -> $ret:ty),* $(,)?) => {
        struct Api {
            $($name:unsafe extern "C" fn($($arg),*) -> $ret,)*
            library:Library,
        }
        impl Api {
            fn load()->Result<Self>{
                unsafe {
                    let library=Library::load_with_flags("archiveint.dll",LOAD_LIBRARY_SEARCH_SYSTEM32)
                        .context("Для этого формата нужна системная библиотека архивов Windows")?;
                    Ok(Self{$($name:*library.get(stringify!($name))?,)*library})
                }
            }
        }
    };
}
api! {
    archive_read_new()->Handle,
    archive_read_free(Handle)->i32,
    archive_read_open_filename_w(Handle,*const u16,usize)->i32,
    archive_read_next_header(Handle,*mut Handle)->i32,
    archive_read_data(Handle,*mut c_void,usize)->isize,
    archive_error_string(Handle)->*const c_char,
    archive_entry_pathname_w(Handle)->*const u16,
    archive_entry_filetype(Handle)->u32,
    archive_entry_hardlink_w(Handle)->*const u16,
    archive_entry_symlink_w(Handle)->*const u16,
    archive_entry_is_encrypted(Handle)->i32,
    archive_entry_size(Handle)->i64,
    archive_entry_size_is_set(Handle)->i32,
    archive_entry_mtime(Handle)->i64,
    archive_entry_mtime_is_set(Handle)->i32,
    archive_format(Handle)->i32,
    archive_filter_code(Handle,i32)->i32,
}

pub(super) struct Stream {
    api: Api,
    archive: Handle,
    index: usize,
}

impl Drop for Stream {
    fn drop(&mut self) {
        unsafe {
            (self.api.archive_read_free)(self.archive);
        }
    }
}

impl Stream {
    pub fn open(path: &Path) -> Result<Self> {
        let api = Api::load()?;
        let archive = unsafe { (api.archive_read_new)() };
        ensure!(!archive.is_null(), "Cannot allocate archive reader");
        let s = Self {
            api,
            archive,
            index: 0,
        };
        unsafe {
            // Some optional filters start external programs. Only enable native codecs.
            for codec in [
                "gzip", "bzip2", "xz", "lzma", "compress", "zstd", "lzip", "rpm",
            ] {
                let name = format!("archive_read_support_filter_{codec}");
                if let Ok(enable) = s.api.library.get::<Enable>(name.as_str()) {
                    let probe = (s.api.archive_read_new)();
                    ensure!(!probe.is_null(), "Cannot allocate filter");
                    let ok = enable(probe) == 0;
                    (s.api.archive_read_free)(probe);
                    if ok {
                        ensure!(enable(archive) == 0, "Failed to enable filter");
                    }
                }
            }
            for format in [
                "7zip", "rar", "rar5", "tar", "ar", "cpio", "cab", "iso9660", "lha", "xar", "zip",
                "warc", "raw",
            ] {
                let name = format!("archive_read_support_format_{format}");
                if let Ok(enable) = s.api.library.get::<Enable>(name.as_str()) {
                    enable(archive);
                }
            }
            let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
            ensure!(
                (s.api.archive_read_open_filename_w)(archive, name.as_ptr(), 128 * 1024) == 0,
                "{}",
                s.error()
            );
        }
        Ok(s)
    }
    fn error(&self) -> String {
        unsafe {
            let error = (self.api.archive_error_string)(self.archive);
            if error.is_null() {
                "Cannot read this archive".into()
            } else {
                CStr::from_ptr(error).to_string_lossy().into_owned()
            }
        }
    }
    fn next(&mut self) -> Result<Option<Handle>> {
        let mut entry = ptr::null_mut();
        let code = unsafe { (self.api.archive_read_next_header)(self.archive, &mut entry) };
        if code == 1 {
            return Ok(None);
        }
        ensure!(code == 0 && !entry.is_null(), "{}", self.error());
        self.index += 1;
        ensure!(self.index <= MAX_ENTRIES, "Archive exceeds 100,000 entries");
        Ok(Some(entry))
    }
    fn format(&self) -> Result<(String, bool)> {
        let kind = unsafe { (self.api.archive_format)(self.archive) } & 0xff0000;
        let filter = match unsafe { (self.api.archive_filter_code)(self.archive, 0) } {
            1 => "GZ",
            2 => "BZ2",
            3 => "Z",
            5 => "LZMA",
            6 => "XZ",
            8 => "RPM",
            9 => "LZ",
            14 => "ZST",
            _ => "",
        };
        let base = match kind {
            0x10000 => "CPIO",
            0x30000 => "TAR",
            0x40000 => "ISO",
            0x50000 => "ZIP",
            0x70000 => "AR",
            0x90000 if !filter.is_empty() => return Ok((filter.into(), true)),
            0xa0000 => "XAR",
            0xb0000 => "LHA",
            0xc0000 => "CAB",
            0xd0000 | 0x100000 => "RAR",
            0xe0000 => "7Z",
            0xf0000 => "WARC",
            _ => bail!("Не удалось распознать формат архива"),
        };
        Ok((
            if filter.is_empty() {
                base.into()
            } else {
                format!("{base}.{filter}")
            },
            false,
        ))
    }
    fn path(&self, e: Handle) -> Result<String> {
        unsafe {
            let p = (self.api.archive_entry_pathname_w)(e);
            ensure!(!p.is_null(), "Cannot read filename");
            let mut n = 0;
            while n < 4097 && *p.add(n) != 0 {
                n += 1;
            }
            ensure!(n <= 4096, "Path too long");
            let name = String::from_utf16(std::slice::from_raw_parts(p, n))?.replace('\\', "/");
            Ok(name.trim_start_matches("./").to_owned())
        }
    }
    fn measured(&mut self, limit: u64, job: &Job) -> Result<u64> {
        let mut buf = vec![0; 128 * 1024];
        let mut count = 0;
        loop {
            job.check()?;
            let n = self.read(&mut buf)?;
            if n == 0 {
                break;
            }
            count += n as u64;
            ensure!(count <= limit, "Unpacked size exceeds 64 GiB");
        }
        Ok(count)
    }
    pub fn catalog(mut self, path: &Path, job: &Job) -> Result<(String, Vec<Item>, usize)> {
        let mut items = Vec::new();
        let mut total = 0;
        let mut skipped = 0;
        let mut format = String::new();
        while let Some(e) = self.next()? {
            job.check()?;
            let (label, raw) = self.format()?;
            format = label;
            let api = &self.api;
            let kind = unsafe { (api.archive_entry_filetype)(e) } & 0o170000;
            let folder = kind == 0o040000;
            if !matches!(kind, 0o040000 | 0o100000)
                || unsafe {
                    !(api.archive_entry_hardlink_w)(e).is_null()
                        || !(api.archive_entry_symlink_w)(e).is_null()
                }
            {
                skipped += 1;
                continue;
            }
            ensure!(
                unsafe { (api.archive_entry_is_encrypted)(e) } == 0,
                "{}",
                job.lang.t(
                    "Этот зашифрованный формат пока не поддерживается",
                    "This encrypted format is not supported"
                )
            );
            let rel = if raw {
                path.file_stem()
                    .context("Missing archive name")?
                    .to_string_lossy()
                    .into_owned()
            } else {
                self.path(e)?
            };
            if folder && matches!(rel.as_str(), "" | ".") {
                continue;
            }
            let name = safe_name(&rel)?;
            let modified = unsafe {
                ((api.archive_entry_mtime_is_set)(e) != 0).then(|| (api.archive_entry_mtime)(e))
            };
            let bytes = if folder {
                0
            } else if unsafe { (api.archive_entry_size_is_set)(e) } != 0 {
                u64::try_from(unsafe { (api.archive_entry_size)(e) })?
            } else {
                self.measured(MAX_BYTES - total, job)?
            };
            ensure!(bytes <= MAX_BYTES - total, "Unpacked size exceeds 64 GiB");
            total += bytes;
            items.push(Item {
                key: name.to_uppercase(),
                path: name,
                bytes,
                packed: 0,
                folder,
                index: self.index - 1,
                modified,
                crc: None,
            });
        }
        Ok((format, items, skipped))
    }
    pub fn seek_entry(&mut self, item: &Item, job: &Job) -> Result<()> {
        ensure!(self.index <= item.index, "Entries requested out of order");
        while self.index <= item.index {
            job.check()?;
            let e = self.next()?.context("Truncated archive")?;
            if self.index == item.index + 1 && !self.format()?.1 {
                ensure!(safe_name(&self.path(e)?)? == item.path, "Archive changed");
            }
        }
        Ok(())
    }
}
impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = unsafe {
            (self.api.archive_read_data)(self.archive, buf.as_mut_ptr().cast(), buf.len())
        };
        if n < 0 {
            return Err(io::Error::other(self.error()));
        }
        Ok(n as usize)
    }
}
