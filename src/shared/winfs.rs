use anyhow::{Context, Result, bail, ensure};
use std::{
    ffi::OsStr,
    fs::{self, File, Metadata, OpenOptions},
    io,
    os::windows::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Component, Path, PathBuf},
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_SHARE_READ, FILE_SHARE_WRITE, GetDiskFreeSpaceExW, MoveFileExW,
};

fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain([0]).collect()
}

pub fn hide(path: &Path) -> Result<()> {
    use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, SetFileAttributesW};
    let dir = wide(path.as_os_str());
    if unsafe { SetFileAttributesW(dir.as_ptr(), FILE_ATTRIBUTE_HIDDEN) } == 0 {
        return Err(io::Error::last_os_error().into());
    }
    Ok(())
}

pub fn meta(p: &Path) -> Result<Option<Metadata>> {
    match fs::symlink_metadata(p) {
        Ok(m) => {
            ensure!(
                m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
                "Links and reparse points are not supported ({})",
                p.display()
            );
            Ok(Some(m))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| p.display().to_string()),
    }
}

pub fn read_locked(path: &Path) -> Result<File> {
    let f = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .with_context(|| path.display().to_string())?;
    let m = f.metadata()?;
    ensure!(
        m.is_file() && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
        "Not a regular file ({})",
        path.display()
    );
    Ok(f)
}

// Hold each ancestor without FILE_SHARE_DELETE so it cannot be renamed underneath a write.
pub fn guard(dir: &Path, mut create: Option<&mut Vec<PathBuf>>) -> Result<Vec<File>> {
    ensure!(
        dir.is_absolute()
            && matches!(dir.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(), std::path::Prefix::Disk(_))),
        "Choose a local Windows drive"
    );
    let mut handles = Vec::new();
    let mut here = PathBuf::new();
    for part in dir.components() {
        here.push(part);
        match part {
            Component::Prefix(_) | Component::RootDir => continue,
            Component::Normal(_) => (),
            _ => bail!("Invalid path"),
        }
        if meta(&here)?.is_none() {
            if let Some(paths) = create.as_mut() {
                fs::create_dir(&here).with_context(|| here.display().to_string())?;
                paths.push(here.clone());
            } else {
                bail!("Missing folder ({})", here.display());
            }
        }
        let lock = OpenOptions::new()
            .access_mode(0)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
            .open(&here)
            .with_context(|| here.display().to_string())?;
        let m = lock.metadata()?;
        ensure!(
            m.is_dir() && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
            "Expected a local folder ({})",
            here.display()
        );
        handles.push(lock);
    }
    Ok(handles)
}

pub fn move_new(src: &Path, dest: &Path) -> Result<()> {
    let src = wide(src.as_os_str());
    let path = wide(dest.as_os_str());
    // Unlike fs::rename, a zero flag never replaces a concurrently created file.
    if unsafe { MoveFileExW(src.as_ptr(), path.as_ptr(), 0) } == 0 {
        return Err(io::Error::last_os_error()).with_context(|| dest.display().to_string());
    }
    Ok(())
}

pub fn check_space(path: &Path, size: u64) -> Result<()> {
    let p = wide(path.as_os_str());
    let mut free = 0u64;
    if unsafe {
        GetDiskFreeSpaceExW(
            p.as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    } != 0
    {
        ensure!(free >= size, "Not enough disk space");
    }
    Ok(())
}

pub fn zone(path: &Path) -> Result<Option<Vec<u8>>> {
    use std::io::Read;
    let mut stream = path.as_os_str().to_os_string();
    stream.push(":Zone.Identifier");
    let mut data = Vec::new();
    match File::open(stream) {
        Ok(f) => {
            f.take(65_537).read_to_end(&mut data)?;
            ensure!(data.len() <= 65_536, "Unexpected Zone.Identifier size");
            Ok(Some(data))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub fn mark(path: &Path, data: Option<&[u8]>) -> Result<()> {
    if let Some(data) = data {
        let mut stream = path.as_os_str().to_os_string();
        stream.push(":Zone.Identifier");
        fs::write(stream, data)?;
    }
    Ok(())
}
