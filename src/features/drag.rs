use super::listing::Listing;
use crate::{
    entities::{Archive, safe_name},
    shared::{Job, winfs},
};
use anyhow::{Context, Result, ensure};
use std::{
    collections::{BTreeSet, HashSet},
    fs::OpenOptions,
    io::Write,
    path::PathBuf,
    sync::{Arc, Weak},
};
use tempfile::{Builder, TempDir};

#[derive(Clone, PartialEq)]
pub struct Selection {
    ids: Vec<usize>,
    prefix: String,
    flatten: bool,
}

impl Selection {
    pub fn from_view(v: &Listing, index: usize) -> Option<Self> {
        let row = v.rows.get(index)?;
        let mut ids = if v.explicit && row.marked > 0 {
            v.selected
                .iter()
                .enumerate()
                .filter_map(|(i, &s)| s.then_some(i))
                .collect::<Vec<_>>()
        } else if row.is_dir() {
            row.members.clone()
        } else {
            vec![row.id]
        };
        ids.sort_unstable();
        let prefix = if v.cwd.is_empty() {
            String::new()
        } else {
            format!("{}/", v.cwd)
        };
        let flat = v.flat || !v.filter.is_empty() || v.only_conflicts;
        let mut names = HashSet::new();
        // Keep relative directories when flattening would collide.
        let flatten = flat
            && ids
                .iter()
                .all(|&i| names.insert(v.zip.items[i].key.rsplit('/').next().unwrap()));
        Some(Self {
            ids,
            prefix,
            flatten,
        })
    }
}

pub struct Prepared {
    _temp: TempDir,
    pub paths: Vec<PathBuf>,
    source: Weak<Archive>,
    selection: Selection,
}
impl Prepared {
    pub fn matches(&self, a: &Arc<Archive>, s: &Selection) -> bool {
        self.source.ptr_eq(&Arc::downgrade(a)) && self.selection == *s
    }
}

pub fn prepare(a: &Arc<Archive>, selection: Selection, job: &Job) -> Result<Prepared> {
    let temp = Builder::new().prefix("Zipturn-").tempdir()?;
    let root = temp.path();
    let _guard = winfs::guard(root, None)?;
    let total = selection.ids.iter().map(|&i| a.items[i].bytes).sum();
    winfs::check_space(root, total)?;
    let mut top = BTreeSet::new();
    let mut done = 0;
    let mut buf = vec![0; 128 * 1024];
    a.read_many(&selection.ids, job, |i, input| {
        let item = &a.items[i];
        let name = if selection.flatten {
            item.path.rsplit('/').next().unwrap()
        } else {
            item.path
                .strip_prefix(&selection.prefix)
                .context("Selection outside current folder")?
        };
        let name = safe_name(name)?;
        top.insert(root.join(name.split('/').next().unwrap()));
        let path = root.join(&name);
        let dir = if item.folder {
            path.as_path()
        } else {
            path.parent().context("Missing parent")?
        };
        let _dir = winfs::guard(dir, Some(&mut Vec::new()))?;
        if item.folder {
            return Ok(());
        }
        let mut out = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)?;
        let mut size = 0;
        loop {
            let n = input.read(&mut buf)?;
            if n == 0 {
                break;
            }
            size += n as u64;
            ensure!(size <= item.bytes, "Invalid file size");
            out.write_all(&buf[..n])?;
            done += n as u64;
            job.advance(done, total)?;
        }
        ensure!(size == item.bytes, "Incomplete entry");
        out.flush()?;
        if let Some(ts) = item.modified
            && let Ok(time) = time::OffsetDateTime::from_unix_timestamp(ts)
        {
            out.set_modified(time.into())?;
        }
        drop(out);
        winfs::mark(&path, a.zone.as_deref())?;
        Ok(())
    })?;
    job.check()?;
    ensure!(!top.is_empty(), "Nothing to copy");
    Ok(Prepared {
        _temp: temp,
        paths: top.into_iter().collect(),
        source: Arc::downgrade(a),
        selection,
    })
}
