use crate::{
    entities::{Archive, Stamp},
    shared::{Job, Lang, winfs},
};
use anyhow::{Context, Result, bail, ensure};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};
use tempfile::{NamedTempFile, TempDir};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Existing {
    Absent,
    File(Stamp),
    Folder,
}

fn inspect(p: &Path, folder: bool) -> Result<Existing> {
    if folder {
        if let Some(meta) = winfs::meta(p)? {
            ensure!(meta.is_dir(), "A file is in the way ({})", p.display());
            return Ok(Existing::Folder);
        }
        Ok(Existing::Absent)
    } else {
        Ok(Stamp::at(p)?.map_or(Existing::Absent, Existing::File))
    }
}

pub struct Plan {
    pub root: PathBuf,
    existing: Vec<Existing>,
}

impl Plan {
    pub fn scan(archive: &Archive, root: PathBuf, job: &Job) -> Result<Self> {
        let root = std::path::absolute(root)?;
        let parent = if root.exists() {
            &root
        } else {
            root.parent().context("Missing destination")?
        };
        let _dir = winfs::guard(parent, None)?;
        let mut checked = HashSet::new();
        let mut existing = Vec::with_capacity(archive.items.len());
        for (i, item) in archive.items.iter().enumerate() {
            job.advance(i as u64, archive.items.len() as u64)?;
            let target = root.join(&item.path);
            for ancestor in target
                .parent()
                .unwrap()
                .ancestors()
                .take_while(|p| *p != root)
            {
                if !checked.insert(ancestor.to_owned()) {
                    break;
                }
                if let Some(m) = winfs::meta(ancestor)? {
                    ensure!(m.is_dir(), "Expected a folder ({})", ancestor.display());
                }
            }
            existing.push(inspect(&target, item.folder)?);
        }
        Ok(Self { root, existing })
    }
    pub fn conflict(&self, i: usize) -> bool {
        matches!(self.existing[i], Existing::File(_))
    }
    pub fn existing_folder(&self, i: usize) -> bool {
        self.existing[i] == Existing::Folder
    }
    pub fn existing_size(&self, i: usize) -> Option<u64> {
        if let Existing::File(s) = self.existing[i] {
            Some(s.size)
        } else {
            None
        }
    }

    pub fn extract(
        &self,
        archive: &Archive,
        selected: &[bool],
        replace: bool,
        job: &Job,
    ) -> Result<Undo> {
        let l = job.lang;
        ensure!(
            selected.len() == archive.items.len() && self.existing.len() == selected.len(),
            "Selection mismatch"
        );
        let ids: Vec<_> = (0..selected.len())
            .filter(|&i| {
                selected[i]
                    && (replace || !self.conflict(i))
                    && self.existing[i] != Existing::Folder
            })
            .collect();
        ensure!(
            !ids.is_empty(),
            "{}",
            l.t(
                "Выбранные файлы уже существуют",
                "The selected files already exist"
            )
        );
        let total = ids.iter().map(|&i| archive.items[i].bytes).sum();
        let mut undo = Undo {
            root: self.root.clone(),
            changes: Vec::new(),
            folders: Vec::new(),
            storage: None,
            kept: false,
        };
        let mut done = 0;
        let action = (|| -> Result<()> {
            let _guard = winfs::guard(&self.root, Some(&mut undo.folders))?;
            winfs::check_space(&self.root, total)?;
            let work = tempfile::Builder::new()
                .prefix(".zipturn-")
                .tempdir_in(&self.root)?;
            winfs::hide(work.path())?;
            let scratch = work.path().to_owned();
            undo.storage = Some(work);
            let mut buffer = vec![0u8; 128 * 1024];
            archive.read_many(&ids, job, |i, file| {
                job.check()?;
                let item = &archive.items[i];
                let dest = self.root.join(&item.path);
                if item.folder {
                    let _dirs = winfs::guard(&dest, Some(&mut undo.folders))?;
                    return Ok(());
                }
                let mut tmp = NamedTempFile::new_in(&scratch)?;
                let mut digest = Sha256::new();
                let mut length = 0u64;
                loop {
                    let n = file.read(&mut buffer).with_context(|| item.path.clone())?;
                    if n == 0 {
                        break;
                    }
                    length += n as u64;
                    ensure!(length <= item.bytes, "Invalid entry size ({})", item.path);
                    digest.update(&buffer[..n]);
                    tmp.write_all(&buffer[..n])?;
                    done += n as u64;
                    job.advance(done, total)?;
                }
                ensure!(length == item.bytes, "Truncated entry ({})", item.path);
                tmp.flush()?;
                if let Some(ts) = item.modified
                    && let Ok(time) = time::OffsetDateTime::from_unix_timestamp(ts)
                {
                    tmp.as_file().set_modified(time.into())?;
                }
                winfs::mark(tmp.path(), archive.zone.as_deref())?;
                let _guard = winfs::guard(dest.parent().unwrap(), Some(&mut undo.folders))?;
                ensure!(
                    inspect(&dest, false)? == self.existing[i],
                    "{} {}",
                    l.t(
                        "Файл изменился. Обновите список.",
                        "Destination changed. Refresh first."
                    ),
                    item.path
                );
                let old = if self.conflict(i) {
                    let p = scratch.join("original").join(&item.path);
                    let _dir = winfs::guard(p.parent().unwrap(), Some(&mut Vec::new()))?;
                    winfs::move_new(&dest, &p)?;
                    Some(p)
                } else {
                    None
                };
                if let Err(e) = tmp.persist_noclobber(&dest) {
                    if let Some(p) = &old
                        && let Err(recovery) = winfs::move_new(p, &dest)
                    {
                        undo.kept = true;
                        bail!(
                            "{} {} ({recovery})",
                            l.t("Оригинал сохранён в", "Original preserved in"),
                            p.display()
                        );
                    }
                    return Err(e.error).with_context(|| dest.display().to_string());
                }
                undo.changes.push(Change {
                    path: dest,
                    hash: digest.finalize().into(),
                    old,
                });
                Ok(())
            })
        })();
        if let Err(e) = action {
            if let Err(restore) = undo.rollback(l) {
                undo.kept = true;
                return Err(e.context(format!(
                    "{} {restore}",
                    l.t("Проверьте восстановление.", "Review recovery.")
                )));
            }
            return Err(e);
        }
        Ok(undo)
    }
}

struct Change {
    path: PathBuf,
    hash: [u8; 32],
    old: Option<PathBuf>,
}

pub struct Undo {
    pub root: PathBuf,
    changes: Vec<Change>,
    folders: Vec<PathBuf>,
    storage: Option<TempDir>,
    kept: bool,
}

impl Drop for Undo {
    fn drop(&mut self) {
        if self.kept
            && let Some(s) = self.storage.take()
        {
            let _ = s.keep();
        }
    }
}

fn hash(path: &Path) -> Result<[u8; 32]> {
    let mut f = winfs::read_locked(path)?;
    let mut h = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        let n = f.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        h.update(&buffer[..n]);
    }
    Ok(h.finalize().into())
}

impl Undo {
    pub fn count(&self) -> usize {
        self.changes.len()
    }
    pub fn replacements(&self) -> usize {
        self.changes.iter().filter(|v| v.old.is_some()).count()
    }
    pub fn revert(&mut self, job: &Job) -> Result<()> {
        for (i, c) in self.changes.iter().enumerate() {
            job.advance(i as u64, self.changes.len() as u64)?;
            let _guard = winfs::guard(c.path.parent().unwrap(), None)?;
            ensure!(
                hash(&c.path)? == c.hash,
                "{} {}",
                job.lang.t(
                    "Файл изменён. Отмена остановлена.",
                    "Edited file. Undo stopped."
                ),
                c.path.display()
            );
            if let Some(old) = &c.old {
                ensure!(
                    winfs::meta(old)?.is_some(),
                    "Missing backup ({})",
                    old.display()
                );
            }
        }
        self.rollback(job.lang)
    }

    fn rollback(&mut self, l: Lang) -> Result<()> {
        if let Some(storage) = &self.storage {
            while let Some(c) = self.changes.last() {
                let _out_guard = winfs::guard(c.path.parent().unwrap(), None)?;
                let _backup_guard = winfs::guard(storage.path(), None)?;
                let withdrawn = storage
                    .path()
                    .join(format!("removed-{}", self.changes.len()));
                winfs::move_new(&c.path, &withdrawn)?;
                // Check the file after the move as well. A writer could have raced the preflight.
                let restore = (|| -> Result<()> {
                    ensure!(
                        hash(&withdrawn)? == c.hash,
                        "{} {}",
                        l.t("Файл изменён.", "Edited file."),
                        c.path.display()
                    );
                    if let Some(old) = &c.old {
                        let _dir = winfs::guard(old.parent().unwrap(), None)?;
                        winfs::move_new(old, &c.path)?;
                    }
                    Ok(())
                })();
                if let Err(e) = restore {
                    self.kept = true;
                    let _ = winfs::move_new(&withdrawn, &c.path);
                    return Err(e.context(format!(
                        "{} {}",
                        l.t("Резервная папка", "Recovery folder"),
                        storage.path().display()
                    )));
                }
                self.changes.pop();
            }
            if self.kept {
                if let Some(s) = self.storage.take() {
                    let _ = s.keep();
                }
            } else {
                self.storage.take().unwrap().close()?;
            }
        }
        for dir in self.folders.iter().rev() {
            if let Some(parent) = dir.parent()
                && let Ok(_lock) = winfs::guard(parent, None)
            {
                let _ = fs::remove_dir(dir);
            }
        }
        Ok(())
    }
}
