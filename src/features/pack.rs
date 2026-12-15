use crate::{
    entities::{MAX_BYTES, MAX_ENTRIES, safe_name},
    shared::{Job, winfs},
};
use anyhow::{Context, Result, ensure};
use std::{
    collections::HashSet,
    io::{BufWriter, Read, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

struct Source {
    path: PathBuf,
    name: String,
    bytes: u64,
    dir: bool,
    modified: Option<zip::DateTime>,
}

pub fn create(paths: &[PathBuf], target: &Path, job: &Job) -> Result<()> {
    build_zip(paths, target, job, false)
}

pub fn create_project(folder: &Path, target: &Path, job: &Job) -> Result<()> {
    ensure!(folder.is_dir(), "Choose a project folder");
    build_zip(&[folder.to_owned()], target, job, true)
}

fn project_entry(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    !matches!(
        name.as_str(),
        ".git" | ".svn" | ".hg" | "node_modules" | "target" | ".venv" | "__pycache__" | ".env"
    ) && (!name.starts_with(".env.") || name == ".env.example")
}

fn build_zip(paths: &[PathBuf], target: &Path, job: &Job, project: bool) -> Result<()> {
    let l = job.lang;
    let parent = target.parent().context("Missing parent")?;
    let _guard = winfs::guard(parent, None)?;
    ensure!(
        !target.try_exists()?,
        "{}",
        l.t(
            "Выберите новое имя. ZIP уже существует.",
            "Choose a new name. The ZIP already exists."
        )
    );
    let mut pending = Vec::new();
    for path in paths {
        let base = if paths.len() == 1 && path.is_dir() {
            path.as_path()
        } else {
            path.parent().context("Select files or a folder")?
        };
        let mut walk = ignore::WalkBuilder::new(path);
        walk.standard_filters(false)
            .git_ignore(project)
            .require_git(false)
            .follow_links(false)
            .filter_entry(move |entry| {
                let name = entry.file_name().to_string_lossy();
                let backup =
                    name.starts_with(".zipturn-") && entry.file_type().is_some_and(|t| t.is_dir());
                entry.depth() == 0 || (!backup && (!project || project_entry(&name)))
            });
        for entry in walk.build() {
            job.check()?;
            let entry = entry?;
            if let Some(err) = entry.error() {
                anyhow::bail!("Cannot read ignore rules ({err})");
            }
            ensure!(
                entry.depth() <= 96 && pending.len() <= MAX_ENTRIES,
                "Too many files or nested directories"
            );
            let _ = winfs::meta(entry.path())?.context("File unavailable")?;
            pending.push((entry.into_path(), base.to_owned()));
        }
    }
    let mut items = Vec::new();
    let mut names = HashSet::new();
    let mut total = 0u64;
    let mut zone = None;
    while let Some((path, base)) = pending.pop() {
        job.check()?;
        let meta = winfs::meta(&path)?.context("File unavailable")?;
        let dir = meta.is_dir();
        ensure!(dir || meta.is_file(), "Unsupported file");
        let rel = path.strip_prefix(&base)?;
        if !rel.as_os_str().is_empty() {
            let name = safe_name(rel.to_str().context("Invalid filename")?)?;
            ensure!(names.insert(name.to_uppercase()), "Duplicate name ({name})");
            ensure!(
                items.len() < MAX_ENTRIES && meta.len() <= MAX_BYTES - total,
                "{}",
                l.t(
                    "Лимит ZIP 100 000 записей и 64 ГиБ",
                    "ZIP limit is 100,000 entries and 64 GiB"
                )
            );
            let bytes = if dir { 0 } else { meta.len() };
            total += bytes;
            let modified = meta.modified().ok().and_then(|date| {
                let utc = time::OffsetDateTime::from(date);
                zip::DateTime::try_from(time::PrimitiveDateTime::new(utc.date(), utc.time())).ok()
            });
            items.push(Source {
                path: path.clone(),
                name,
                bytes,
                dir,
                modified,
            });
        }
    }
    ensure!(
        !items.is_empty(),
        "{}",
        l.t("В папке нет файлов", "Empty folder")
    );
    items.sort_by(|a, b| a.name.cmp(&b.name));
    let mut tmp = NamedTempFile::new_in(parent)?;
    {
        let mut writer = ZipWriter::new(BufWriter::new(tmp.as_file_mut()));
        let mut done = 0;
        let mut buf = vec![0u8; 128 * 1024];
        for s in items {
            job.check()?;
            let mut opts = SimpleFileOptions::default()
                .compression_method(CompressionMethod::Deflated)
                .large_file(s.bytes >= 0xff00_0000);
            if let Some(date) = s.modified {
                opts = opts.last_modified_time(date);
            }
            if s.dir {
                writer.add_directory(s.name, opts)?;
                continue;
            }
            let mut file = winfs::read_locked(&s.path)?;
            if zone.is_none() && winfs::zone(&s.path)?.is_some() {
                zone = Some(b"[ZoneTransfer]\r\nZoneId=3\r\n".as_slice());
            }
            ensure!(
                file.metadata()?.len() == s.bytes,
                "File changed ({})",
                s.name
            );
            writer.start_file(s.name, opts)?;
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                writer.write_all(&buf[..n])?;
                done += n as u64;
                job.advance(done, total)?;
            }
        }
        ensure!(done == total, "Source changed");
        writer.finish()?.flush()?;
    }
    job.check()?;
    winfs::mark(tmp.path(), zone)?;
    tmp.persist_noclobber(target).map_err(|e| e.error)?;
    Ok(())
}
