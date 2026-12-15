use anyhow::Result;
use std::{fs, sync::Arc};
use tempfile::tempdir;
use zipturn::{
    entities::Archive,
    features::{
        Plan, create,
        drag::{Selection, prepare},
        listing::{Listing, Sort},
    },
    shared::{Job, Lang, winfs},
};

fn fixture() -> Result<(tempfile::TempDir, Listing)> {
    let t = tempdir()?;
    let job = Job::new(Lang::Ru);
    let src = t.path().join("input");
    fs::create_dir_all(src.join("one/empty"))?;
    fs::create_dir_all(src.join("two"))?;
    fs::write(src.join("one/report.txt"), "report 1")?;
    fs::write(src.join("two/report.txt"), "report 2")?;
    fs::write(src.join("test.txt"), "test")?;
    fs::write(src.join("cat.txt"), "meow")?;
    let path = t.path().join("items.zip");
    create(&[src], &path, &job)?;
    winfs::mark(&path, Some(b"[ZoneTransfer]\r\nZoneId=3\r\n"))?;
    let a = Arc::new(Archive::open(&path, &job)?);
    let p = Plan::scan(&a, t.path().join("out"), &job)?;
    Ok((t, Listing::new(a, Arc::new(p))))
}

#[test]
fn single_drag_in_current_folder_uses_only_the_leaf_name() -> Result<()> {
    let (_t, mut view) = fixture()?;
    assert_eq!(view.rows.len(), 4);
    view.navigate("one".into());
    let row = view
        .rows
        .iter()
        .position(|row| view.zip.items[row.id].path.ends_with("report.txt"))
        .unwrap();
    let job = Job::new(Lang::Ru);
    let selected = Selection::from_view(&view, row).unwrap();
    let batch = prepare(&view.zip, selected.clone(), &job)?;
    assert!(batch.matches(&view.zip, &selected));
    assert_eq!(batch.paths.len(), 1);
    let file = batch.paths[0].clone();
    assert_eq!(file.file_name().unwrap(), "report.txt");
    assert_eq!(fs::read_to_string(&file)?, "report 1");
    assert!(winfs::zone(&file)?.is_some());
    drop(batch);
    assert!(!file.exists());
    view.up(0);
    assert!(view.cwd.is_empty());
    assert_eq!(view.rows[view.cursor].directory.as_deref(), Some("one"));
    Ok(())
}

#[test]
fn folder_drag_keeps_empty_folders_and_not_its_neighbors() -> Result<()> {
    let (_t, view) = fixture()?;
    let selected = Selection::from_view(&view, 0).unwrap();
    let batch = prepare(&view.zip, selected, &Job::new(Lang::En))?;
    assert_eq!(batch.paths.len(), 1);
    assert!(batch.paths[0].join("empty").is_dir());
    assert!(batch.paths[0].join("report.txt").is_file());
    Ok(())
}

#[test]
fn search_with_same_leaf_names_keeps_both_paths() -> Result<()> {
    let (_t, mut view) = fixture()?;
    view.filter = "REPORT".into();
    view.rebuild();
    assert_eq!(view.rows.len(), 2);
    view.mark_row(0, true);
    view.range(1);
    let selected = Selection::from_view(&view, 0).unwrap();
    let batch = prepare(&view.zip, selected, &Job::new(Lang::En))?;
    assert_eq!(batch.paths.len(), 2);
    for (i, p) in batch.paths.iter().enumerate() {
        assert_eq!(
            fs::read_to_string(p.join("report.txt"))?,
            format!("report {}", i + 1)
        );
    }
    view.set_order(Sort::Size);
    assert_eq!(view.visible_selected, 2);
    Ok(())
}

#[test]
fn cancelled_drag_never_writes_to_the_destination() -> Result<()> {
    let (_t, view) = fixture()?;
    let job = Job::new(Lang::En);
    job.cancel();
    assert!(prepare(&view.zip, Selection::from_view(&view, 0).unwrap(), &job).is_err());
    assert!(!view.plan.root.exists());
    Ok(())
}
