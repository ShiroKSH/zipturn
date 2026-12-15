use crate::{
    entities::Archive,
    shared::{Job, winfs},
};
use anyhow::{Context, Result, ensure};
use std::{io::Write, path::Path};
use tempfile::NamedTempFile;

pub fn can_open(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "txt"
            | "png"
            | "jpg"
            | "jpeg"
            | "bmp"
            | "gif"
            | "webp"
            | "wav"
            | "mp3"
            | "mp4"
            | "mkv"
            | "avi"
            | "flac"
            | "pdf"
            | "docx"
            | "pptx"
            | "xlsx"
            | "odt"
            | "ods"
            | "odp"
    )
}

pub fn save_entry(a: &Archive, id: usize, path: &Path, job: &Job) -> Result<()> {
    let item = a.items.get(id).context("No such file")?;
    ensure!(!item.folder, "Cannot export directory");
    let parent = path.parent().context("Missing parent folder")?;
    let _guard = winfs::guard(parent, None)?;
    let l = job.lang;
    ensure!(
        !path.try_exists()?,
        "{}",
        l.t(
            "Файл уже существует. Выберите другое имя.",
            "File already exists. Choose another name."
        )
    );
    winfs::check_space(parent, item.bytes)?;
    let mut tmp = NamedTempFile::new_in(parent)?;
    let mut buf = vec![0; 128 * 1024];
    a.read_many(&[id], job, |_, r| {
        let mut size = 0;
        loop {
            let n = r.read(&mut buf)?;
            if n == 0 {
                break;
            }
            size += n as u64;
            ensure!(size <= item.bytes, "Invalid file size");
            job.advance(size, item.bytes)?;
            tmp.write_all(&buf[..n])?;
        }
        ensure!(size == item.bytes, "Invalid file size");
        Ok(())
    })?;
    tmp.flush()?;
    job.check()?;
    winfs::mark(tmp.path(), a.zone.as_deref())?;
    tmp.persist_noclobber(path).map_err(|e| e.error)?;
    Ok(())
}
