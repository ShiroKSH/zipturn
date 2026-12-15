use std::{fs, io::Write, path::Path, sync::Arc};
use tempfile::tempdir;
use zip::{ZipWriter, write::SimpleFileOptions};
use zipturn::{
    entities::{Archive, safe_name},
    features::{
        Plan, create,
        listing::{Listing, Sort},
    },
    shared::{Job, Lang, winfs},
};
fn job() -> Job {
    Job::new(Lang::En)
}
fn make(path: &Path, entries: &[(&str, &str)]) {
    let mut w = ZipWriter::new(fs::File::create(path).unwrap());
    for (name, data) in entries {
        w.start_file(*name, SimpleFileOptions::default()).unwrap();
        w.write_all(data.as_bytes()).unwrap();
    }
    w.finish().unwrap();
}

#[test]
fn round_trip_unicode_empty_directories_and_undo() {
    let t = tempdir().unwrap();
    let input = t.path().join("docs");
    fs::create_dir_all(input.join("empty")).unwrap();
    fs::create_dir_all(input.join("фото")).unwrap();
    fs::write(input.join("фото/май.txt"), "пример").unwrap();
    let path = t.path().join("test.zip");
    create(&[input], &path, &job()).unwrap();
    let a = Archive::open(&path, &job()).unwrap();
    assert_eq!(a.items.len(), 2);
    let out = t.path().join("preview");
    let plan = Plan::scan(&a, out.clone(), &job()).unwrap();
    assert!(!out.exists());
    let mut undo = plan.extract(&a, &[true, true], false, &job()).unwrap();
    assert_eq!(
        fs::read_to_string(out.join("фото/май.txt")).unwrap(),
        "пример"
    );
    assert!(out.join("empty").is_dir());
    undo.revert(&job()).unwrap();
    assert!(!out.exists());
}

#[test]
fn replacement_is_opt_in_and_undo_keeps_edits() {
    let t = tempdir().unwrap();
    let path = t.path().join("abc.zip");
    let out = t.path().join("abc");
    fs::create_dir(&out).unwrap();
    let old = out.join("settings.txt");
    let new = out.join("readme.md");
    fs::write(&old, "original").unwrap();
    make(
        &path,
        &[("settings.txt", "replacement"), ("readme.md", "new")],
    );
    let a = Archive::open(&path, &job()).unwrap();
    let p = Plan::scan(&a, out.clone(), &job()).unwrap();
    let mut first = p.extract(&a, &[true, true], false, &job()).unwrap();
    assert_eq!(first.count(), 1);
    assert_eq!(fs::read_to_string(&old).unwrap(), "original");
    first.revert(&job()).unwrap();
    let mut second = p.extract(&a, &[true, true], true, &job()).unwrap();
    assert_eq!(second.replacements(), 1);
    assert_eq!(fs::read_to_string(&old).unwrap(), "replacement");
    fs::write(&new, "MOD").unwrap();
    assert!(second.revert(&job()).is_err());
    assert_eq!(fs::read_to_string(&new).unwrap(), "MOD");
    assert_eq!(fs::read_to_string(&old).unwrap(), "replacement");
    fs::write(&new, "new").unwrap();
    second.revert(&job()).unwrap();
    assert!(!new.exists());
    assert_eq!(fs::read_to_string(&old).unwrap(), "original");
}

#[test]
fn destination_race_rolls_back_previous_writes() {
    let t = tempdir().unwrap();
    let zip = t.path().join("demo.zip");
    make(
        &zip,
        &[("a.txt", "changed"), ("nested/b", "added"), ("c", "stale")],
    );
    let a = Archive::open(&zip, &job()).unwrap();
    fs::write(t.path().join("a.txt"), "original").unwrap();
    let p = Plan::scan(&a, t.path().into(), &job()).unwrap();
    fs::write(t.path().join("c"), "keep").unwrap();
    assert!(p.extract(&a, &[true; 3], true, &job()).is_err());
    assert_eq!(
        fs::read_to_string(t.path().join("a.txt")).unwrap(),
        "original"
    );
    assert!(!t.path().join("nested").exists());
    assert_eq!(fs::read_to_string(t.path().join("c")).unwrap(), "keep");
}

#[test]
fn windows_paths_and_ambiguous_names() {
    for s in [
        "../bad",
        "/abs",
        r"\\host\a",
        r"C:\a",
        r"ok\..\x",
        "x:stream",
        "./x",
        "NUL.txt",
        "a/COM2.bin",
        "a/prn .txt",
        "bad. ",
        ".. /file",
        "a//b",
        "a\u{202e}exe.txt",
    ] {
        assert!(safe_name(s).is_err(), "{s}");
    }
    let t = tempdir().unwrap();
    let zip = t.path().join("demo.zip");
    for entries in [
        [("Readme", "x"), ("README", "y")],
        [("dir", "x"), ("dir/x/y", "y")],
    ] {
        make(&zip, &entries);
        assert!(Archive::open(&zip, &job()).is_err());
    }
}

#[test]
fn cancelled_and_existing_outputs_are_untouched() {
    let t = tempdir().unwrap();
    let src = t.path().join("x.bin");
    let target = t.path().join("out.zip");
    fs::write(&src, "abc").unwrap();
    let cancelled = job();
    cancelled.cancel();
    assert!(create(std::slice::from_ref(&src), &target, &cancelled).is_err());
    assert!(!target.exists());
    fs::write(&target, "original").unwrap();
    assert!(create(&[src], &target, &job()).is_err());
    assert_eq!(fs::read_to_string(&target).unwrap(), "original");
}

#[test]
fn mark_of_the_web_follows_the_unpacked_file() {
    let t = tempdir().unwrap();
    let zip = t.path().join("download.zip");
    make(&zip, &[("note.txt", "abc")]);
    let zone = b"[ZoneTransfer]\r\nZoneId=3\r\n";
    winfs::mark(&zip, Some(zone)).unwrap();
    let a = Archive::open(&zip, &job()).unwrap();
    let p = Plan::scan(&a, t.path().into(), &job()).unwrap();
    let _undo = p.extract(&a, &[true], false, &job()).unwrap();
    assert_eq!(
        winfs::zone(&t.path().join("note.txt")).unwrap().as_deref(),
        Some(zone.as_slice())
    );
}

#[test]
fn listing_keeps_selection_across_filter_and_order() {
    let t = tempdir().unwrap();
    let p = t.path().join("many.zip");
    let mut w = ZipWriter::new(fs::File::create(&p).unwrap());
    for i in 0..10_000 {
        w.start_file(
            format!("tree/f{i:05}.txt"),
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
        )
        .unwrap();
        w.write_all(i.to_string().as_bytes()).unwrap();
    }
    w.finish().unwrap();
    let a = Arc::new(Archive::open(&p, &job()).unwrap());
    let plan = Plan::scan(&a, t.path().join("out"), &job()).unwrap();
    let mut view = Listing::new(a, Arc::new(plan));
    view.filter = "F099".into();
    view.rebuild();
    assert_eq!(view.visible.len(), 100);
    view.toggle_visible();
    view.filter.clear();
    view.set_order(Sort::Size);
    assert_eq!(view.count, 9900);
    assert_eq!(view.visible_selected, 9900);
    assert!(!view.selected[9999]);
    assert!(view.selected[0]);
    view.filter = "F099".into();
    view.rebuild();
    view.select_matches();
    view.filter.clear();
    view.rebuild();
    assert_eq!(view.count, 100);
    assert_eq!(view.visible_selected, 100);
    assert!(view.selected[9999]);
    assert!(!view.selected[0]);
}
