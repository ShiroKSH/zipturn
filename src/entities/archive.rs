use crate::shared::{Job, winfs};
use anyhow::{Context, Result, ensure};
use std::{
    collections::HashSet,
    fs::File,
    io::{BufReader, Read, Seek},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::Mutex,
};
use zip::ZipArchive;

pub const MAX_ENTRIES: usize = 100_000;
pub const MAX_BYTES: u64 = 64 * 1024 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Stamp {
    pub size: u64,
    written: u64,
    created: u64,
}

impl Stamp {
    pub fn at(path: &Path) -> Result<Option<Self>> {
        let Some(m) = winfs::meta(path)? else {
            return Ok(None);
        };
        ensure!(m.is_file(), "A folder already exists at {}", path.display());
        Ok(Some(Self {
            size: m.len(),
            written: m.last_write_time(),
            created: m.creation_time(),
        }))
    }
}

pub struct Item {
    pub path: String,
    pub key: String,
    pub bytes: u64,
    pub packed: u64,
    pub folder: bool,
    pub index: usize,
    pub modified: Option<i64>,
    pub crc: Option<u32>,
}

pub struct Archive {
    pub path: PathBuf,
    pub items: Vec<Item>,
    pub total: u64,
    pub packed: u64,
    backend: Backend,
    pub format: String,
    pub skipped: usize,
    pub zone: Option<Vec<u8>>,
}

pub fn safe_name(raw: &str) -> Result<String> {
    let normalized = raw.replace('\\', "/");
    let name = normalized.strip_suffix('/').unwrap_or(&normalized);
    ensure!(
        !name.is_empty() && name.len() <= 4096 && name.split('/').count() <= 96,
        "Invalid archive path length"
    );
    for component in name.split('/') {
        let stem = component
            .split('.')
            .next()
            .unwrap_or("")
            .trim_end()
            .to_ascii_uppercase();
        let reserved = matches!(
            stem.as_str(),
            "CON" | "NUL" | "PRN" | "AUX" | "CONIN$" | "CONOUT$" | "CLOCK$"
        ) || stem
            .strip_prefix("COM")
            .or_else(|| stem.strip_prefix("LPT"))
            .is_some_and(|n| {
                matches!(
                    n,
                    "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            });
        ensure!(!component.is_empty() && !reserved && !component.ends_with(['.',' ']) &&
            component.encode_utf16().count()<=255 && !component.chars().any(|c| c.is_control() ||
                matches!(c,':'|'*'|'?'|'"'|'<'|'>'|'|'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')),
            "Unsupported or unsafe archive path ({})",name.escape_debug());
    }
    Ok(name.to_owned())
}

pub const EXTENSIONS: &[&str] = &[
    "zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "tbz", "tbz2", "xz", "txz", "zst", "tzst",
    "cab", "iso", "lz", "lzma", "tlz", "z", "cpio", "ar", "deb", "rpm", "lha", "lzh", "xar",
    "warc", "jar", "war", "apk", "aab", "epub", "cbz", "cbr", "cb7", "whl", "nupkg", "vsix", "xpi",
    "zipx", "ipa", "kmz", "msix",
];
pub fn is_archive(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.iter().any(|v| e.eq_ignore_ascii_case(v)))
}

#[derive(Debug)]
struct PasswordRequired;
impl std::fmt::Display for PasswordRequired {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ZIP password required")
    }
}
impl std::error::Error for PasswordRequired {}
pub fn needs_password(e: &anyhow::Error) -> bool {
    e.is::<PasswordRequired>()
}

enum Backend {
    Zip {
        reader: Mutex<ZipArchive<BufReader<File>>>,
        password: zeroize::Zeroizing<String>,
    },
    System {
        _source: File,
        _parents: Vec<File>,
    },
}

impl Archive {
    pub fn open(path: &Path, job: &Job) -> Result<Self> {
        Self::unlock(path, zeroize::Zeroizing::default(), job)
    }

    pub fn unlock(path: &Path, password: zeroize::Zeroizing<String>, job: &Job) -> Result<Self> {
        let l = job.lang;
        let path = std::path::absolute(path)?;
        let parent = path.parent().context("Missing archive directory")?;
        let parents = winfs::guard(parent, None)?;
        let mut file = winfs::read_locked(&path)?;
        let packed = file.metadata()?.len();
        let mut signature = [0u8; 4];
        let count = file.read(&mut signature)?;
        file.rewind()?;
        let zone = winfs::zone(&path)?;
        let zip_magic = matches!(&signature, b"PK\x03\x04" | b"PK\x05\x06" | b"PK\x07\x08");
        ensure!(count > 0, "{}", l.t("Файл пуст", "Empty file"));
        let (format, mut items, backend, skipped) = if zip_magic {
            let mut z = ZipArchive::new(BufReader::new(file))
                .context(l.t("Не удалось прочитать ZIP", "Cannot read ZIP"))?;
            ensure!(z.len() <= MAX_ENTRIES, "Archive exceeds 100,000 entries");
            ensure!(!z.has_duplicate_names(), "Duplicate ZIP entries");
            let mut items = Vec::with_capacity(z.len());
            let mut encrypted = None;
            let mut skipped = 0;
            for i in 0..z.len() {
                job.advance(i as u64, z.len() as u64 * 2)?;
                let info = z.by_index_data(i)?;
                if info.is_symlink() {
                    skipped += 1;
                    continue;
                }
                if info.encrypted() && encrypted.is_none() {
                    encrypted = Some(i);
                }
                let original = info.name()?.replace('\\', "/");
                let raw = original.trim_start_matches("./");
                if info.is_dir() && matches!(raw, "" | ".") {
                    continue;
                }
                let rel = safe_name(raw)?;
                let folder = info.is_dir();
                ensure!(!folder || info.size() == 0, "Invalid folder entry");
                let modified = info
                    .last_modified()
                    .and_then(|d| time::PrimitiveDateTime::try_from(d).ok())
                    .map(|d| d.assume_utc().unix_timestamp());
                items.push(Item {
                    key: rel.to_uppercase(),
                    path: rel,
                    bytes: info.size(),
                    packed: info.compressed_size(),
                    folder,
                    index: i,
                    modified,
                    crc: Some(info.crc32()),
                });
            }
            ensure!(!z.has_overlapping_entries()?, "Overlapping ZIP entries");
            if let Some(i) = encrypted
                && (password.is_empty() || z.by_index_decrypt(i, password.as_bytes()).is_err())
            {
                return Err(PasswordRequired.into());
            }
            (
                "ZIP".to_owned(),
                items,
                Backend::Zip {
                    reader: Mutex::new(z),
                    password,
                },
                skipped,
            )
        } else {
            let (label, items, skipped) =
                super::native::Stream::open(&path)?.catalog(&path, job)?;
            (
                label,
                items,
                Backend::System {
                    _source: file,
                    _parents: parents,
                },
                skipped,
            )
        };
        let mut names = HashSet::new();
        let mut total = 0;
        for item in &items {
            ensure!(
                names.insert(item.key.as_str()),
                "Duplicate name ({})",
                item.path
            );
            ensure!(
                item.bytes <= MAX_BYTES - total,
                "{}",
                l.t(
                    "Архив после распаковки больше 64 ГиБ",
                    "Unpacked size exceeds 64 GiB"
                )
            );
            total += item.bytes;
        }
        let mut parents = HashSet::new();
        for item in &items {
            for (end, _) in item.key.match_indices('/') {
                if let Some(key) = names.get(&item.key[..end]) {
                    parents.insert((*key).to_owned());
                }
            }
        }
        ensure!(
            items.iter().all(|i| i.folder || !parents.contains(&i.key)),
            "File and directory share a path"
        );
        items.retain(|i| !i.folder || !parents.contains(&i.key));
        ensure!(
            !items.is_empty(),
            "{}",
            l.t(
                "В архиве нет доступных файлов",
                "No readable files in archive"
            )
        );
        job.check()?;
        Ok(Self {
            path,
            format,
            items,
            total,
            packed,
            backend,
            zone,
            skipped,
        })
    }

    pub fn read_many(
        &self,
        ids: &[usize],
        job: &Job,
        mut visit: impl FnMut(usize, &mut dyn Read) -> Result<()>,
    ) -> Result<()> {
        match &self.backend {
            Backend::Zip { reader, password } => {
                let mut z = reader
                    .lock()
                    .map_err(|_| anyhow::anyhow!("Reopen the ZIP"))?;
                for &id in ids {
                    job.check()?;
                    let item = self.items.get(id).context("No such entry")?;
                    let mut file = if password.is_empty() {
                        z.by_index(item.index)
                    } else {
                        z.by_index_decrypt(item.index, password.as_bytes())
                    }
                    .with_context(|| item.path.clone())?;
                    visit(id, &mut file)?;
                }
            }
            Backend::System { .. } => {
                let mut stream = super::native::Stream::open(&self.path)?;
                for &id in ids {
                    let item = self.items.get(id).context("No such entry")?;
                    stream.seek_entry(item, job)?;
                    visit(id, &mut stream).with_context(|| item.path.clone())?;
                }
            }
        }
        Ok(())
    }
    pub fn test(&self, job: &Job) -> Result<()> {
        let ids = (0..self.items.len())
            .filter(|&i| !self.items[i].folder)
            .collect::<Vec<_>>();
        let mut buf = vec![0; 128 * 1024];
        let mut done = 0;
        self.read_many(&ids, job, |i, r| {
            let item = &self.items[i];
            let mut size = 0;
            loop {
                let n = r.read(&mut buf).with_context(|| item.path.clone())?;
                if n == 0 {
                    break;
                }
                size += n as u64;
                done += n as u64;
                ensure!(size <= item.bytes, "Invalid size ({})", item.path);
                job.advance(done, self.total)?;
            }
            ensure!(size == item.bytes, "Incomplete entry ({})", item.path);
            Ok(())
        })
    }

    pub fn default_folder(&self) -> PathBuf {
        let mut dest = self.path.with_extension("");
        if self.format.starts_with("TAR.")
            && dest
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("tar"))
        {
            dest = dest.with_extension("");
        }
        if dest == self.path
            || dest.is_file()
            || dest
                .file_name()
                .is_none_or(|n| safe_name(&n.to_string_lossy()).is_err())
        {
            dest = self.path.with_file_name("Extracted");
        }
        dest
    }
}
