use std::{fs, io::Write, sync::Arc};
use tempfile::tempdir;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};
use zipturn::{
    entities::Archive,
    features::{Plan, Preview, create, create_project, listing::Listing, preview},
    shared::{Job, Lang},
};

#[test]
fn project_rules_only_apply_when_requested() {
    let t = tempdir().unwrap();
    let job = Job::new(Lang::Ru);
    let root = t.path().join("app");
    let files = [
        ".git/config",
        "node_modules/app/lib.js",
        "target/bin",
        "dist/out.js",
        "a.tmp",
        ".env",
        ".env.local",
        ".env.example",
        "main.rs",
        ".zipturn-notes",
        "src/skip.log",
        "src/good.log",
    ];
    for name in files {
        let file = root.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "").unwrap();
    }
    fs::write(root.join(".gitignore"), "dist/\n*.tmp\n").unwrap();
    fs::write(root.join("src/.gitignore"), "skip.log\n").unwrap();
    let full = t.path().join("full.zip");
    let project = t.path().join("project.zip");
    create(std::slice::from_ref(&root), &full, &job).unwrap();
    create_project(&root, &project, &job).unwrap();
    let plain = Archive::open(&full, &job).unwrap();
    for name in files {
        assert!(plain.items.iter().any(|e| e.path == name), "{name}");
    }
    let filtered = Archive::open(&project, &job).unwrap();
    let names = filtered
        .items
        .iter()
        .map(|e| e.path.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        [
            ".env.example",
            ".gitignore",
            ".zipturn-notes",
            "main.rs",
            "src/.gitignore",
            "src/good.log"
        ]
    );
}

#[test]
fn previews_in_memory_for_text_images_binary_and_oversize() {
    let t = tempdir().unwrap();
    let job = Job::new(Lang::En);
    let root = t.path().join("assets");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("a.md"), "Кошка на окне").unwrap();
    fs::write(
        root.join("b.png"),
        include_bytes!(concat!(env!("OUT_DIR"), "/mark.png")),
    )
    .unwrap();
    fs::write(root.join("c.bin"), [1, 0, 2]).unwrap();
    fs::write(root.join("d.log"), vec![b'a'; 256 * 1024 + 1]).unwrap();
    let target = t.path().join("sample.zip");
    create(&[root], &target, &job).unwrap();
    let a = Archive::open(&target, &job).unwrap();
    assert!(matches!(preview(&a,0,&job).unwrap(),Preview::Text(s) if s=="Кошка на окне"));
    assert!(matches!(
        preview(&a, 1, &job).unwrap(),
        Preview::Photo {
            width: 128,
            height: 128,
            ..
        }
    ));
    for i in [2, 3] {
        assert!(matches!(
            preview(&a, i, &job).unwrap(),
            Preview::Info { .. }
        ));
    }
    assert!(!a.default_folder().exists());
}

#[test]
fn crc_failure_reverts_files_already_extracted() {
    let t = tempdir().unwrap();
    let job = Job::new(Lang::En);
    let path = t.path().join("bad.zip");
    let mut w = ZipWriter::new(fs::File::create(&path).unwrap());
    for name in ["a.txt", "b.txt"] {
        w.start_file(
            name,
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
        )
        .unwrap();
        write!(w, "payload-{name}").unwrap();
    }
    drop(w.finish().unwrap());
    let mut raw = fs::read(&path).unwrap();
    let pos = raw.windows(13).position(|s| s == b"payload-b.txt").unwrap();
    raw[pos] ^= 1;
    fs::write(&path, raw).unwrap();
    let a = Archive::open(&path, &job).unwrap();
    let out = t.path().join("out");
    let plan = Plan::scan(&a, out.clone(), &job).unwrap();
    assert!(plan.extract(&a, &[true, true], false, &job).is_err());
    assert!(!out.exists());
}

#[test]
fn empty_directories_already_there_do_not_count_as_writes() {
    let t = tempdir().unwrap();
    let job = Job::new(Lang::En);
    let root = t.path().join("tree");
    fs::create_dir_all(root.join("empty")).unwrap();
    let target = t.path().join("tree.zip");
    create(std::slice::from_ref(&root), &target, &job).unwrap();
    let a = Arc::new(Archive::open(&target, &job).unwrap());
    let plan = Arc::new(Plan::scan(&a, root, &job).unwrap());
    let mut view = Listing::new(a, plan);
    assert_eq!(view.will_write(), 0);
    view.toggle(0);
    view.toggle(0);
    view.replace = true;
    assert_eq!(view.will_write(), 0);
}
