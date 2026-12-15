use std::{fs, io::Write};
use tempfile::tempdir;
use zip::{AesMode, ZipWriter, write::SimpleFileOptions};
use zipturn::{
    entities::{Archive, is_archive, needs_password},
    features::{Plan, Preview, preview},
    shared::{Job, Lang},
};

#[test]
fn password_zip_requires_the_correct_password() {
    let t = tempdir().unwrap();
    let job = Job::new(Lang::Ru);
    let path = t.path().join("photo.ZIP");
    let mut w = ZipWriter::new(fs::File::create(&path).unwrap());
    w.start_file(
        "message.txt",
        SimpleFileOptions::default().with_aes_encryption(AesMode::Aes256, "пример"),
    )
    .unwrap();
    w.write_all(b"archive").unwrap();
    drop(w.finish().unwrap());
    assert!(is_archive(&path));
    assert!(needs_password(&Archive::open(&path, &job).err().unwrap()));
    assert!(needs_password(
        &Archive::unlock(&path, "incorrect".to_string().into(), &job)
            .err()
            .unwrap()
    ));
    let a = Archive::unlock(&path, "пример".to_string().into(), &job).unwrap();
    a.test(&job).unwrap();
    assert!(matches!(preview(&a,0,&job).unwrap(),Preview::Text(s) if s=="archive"));
}

#[test]
fn windows_gzip_stream_can_be_extracted_and_undone() {
    let t = tempdir().unwrap();
    let job = Job::new(Lang::En);
    let path = t.path().join("hello.txt.gz");
    fs::write(
        &path,
        [
            31, 139, 8, 0, 0, 0, 0, 0, 0, 3, 203, 72, 205, 201, 201, 7, 0, 134, 166, 16, 54, 5, 0,
            0, 0,
        ],
    )
    .unwrap();
    let a = Archive::open(&path, &job).unwrap();
    assert_eq!(a.format, "GZ");
    assert_eq!(a.items[0].path, "hello.txt");
    assert!(matches!(preview(&a,0,&job).unwrap(),Preview::Text(s) if s=="hello"));
    let out = t.path().join("out");
    let p = Plan::scan(&a, out.clone(), &job).unwrap();
    let mut undo = p.extract(&a, &[true], false, &job).unwrap();
    assert_eq!(fs::read(out.join("hello.txt")).unwrap(), b"hello");
    undo.revert(&job).unwrap();
    assert!(!out.exists());
}

#[test]
fn arbitrary_file_is_not_a_raw_archive() {
    let t = tempdir().unwrap();
    let path = t.path().join("fake.rar");
    fs::write(&path, "ordinary text").unwrap();
    assert!(Archive::open(&path, &Job::new(Lang::En)).is_err());
}
