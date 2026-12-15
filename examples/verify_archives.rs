use anyhow::{Context, Result, ensure};
use std::{fs, path::PathBuf};
use tempfile::tempdir;
use zipturn::{
    entities::Archive,
    features::{Plan, preview},
    shared::{Job, Lang},
};

fn verify(path: PathBuf) -> Result<()> {
    let dir = tempdir()?;
    let out = dir.path().join("out");
    let job = Job::new(Lang::Ru);
    let a = Archive::open(&path, &job)?;
    a.test(&job)?;
    let plan = Plan::scan(&a, out.clone(), &job)?;
    let mut undo = plan.extract(&a, &vec![true; a.items.len()], false, &job)?;
    for (i, item) in a.items.iter().enumerate() {
        if !item.folder {
            let _ = preview(&a, i, &job)?;
            ensure!(
                fs::metadata(out.join(&item.path))?.len() == item.bytes,
                "Size mismatch"
            );
        }
    }
    undo.revert(&job)?;
    ensure!(!out.exists(), "Failed to undo");
    println!(
        "OK {} {} {}",
        a.format,
        a.items.len(),
        path.file_name().unwrap().to_string_lossy()
    );
    Ok(())
}
fn main() -> Result<()> {
    let mut failures = 0;
    for arg in std::env::args_os().skip(1) {
        let path = PathBuf::from(arg);
        let name = path.file_name().context("Missing file")?.to_owned();
        if let Err(e) = verify(path) {
            failures += 1;
            eprintln!("FAIL {name:?} {e:#}");
        }
    }
    ensure!(failures == 0, "{failures} format errors");
    Ok(())
}
