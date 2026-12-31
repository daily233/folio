use crate::{
    db::VaultDb,
    delete::{delete_all, LocalDeleteMode},
    enrichment::enrich,
    import::{import_tree, ImportMode},
    scanner::{scan_import, scan_vault},
};
use std::{fs, sync::Mutex};

#[test]
fn parallel_copy_move_filters_and_progress() {
    for mode in [ImportMode::Copy, ImportMode::Move] {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("vault");
        let src = tmp.path().join("src");
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(src.join("a/b")).unwrap();
        fs::create_dir_all(src.join("cache")).unwrap();
        for file in [".hidden", "cache/frame.jpg", "Thumbs.db"] {
            fs::write(src.join(file), "ignore").unwrap();
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(src.join("a"), src.join("link")).unwrap();
        for i in 0..128 {
            fs::write(src.join(format!("a/b/{i}")), i.to_string()).unwrap();
        }
        #[cfg(unix)]
        let old = std::os::unix::fs::MetadataExt::ino(&fs::metadata(src.join("a/b/1")).unwrap());
        let events = Mutex::new(Vec::new());
        let paths =
            [src.as_path(), root.as_path(), tmp.path()].map(|p| p.to_string_lossy().into_owned());
        let result = import_tree(
            &root,
            &root,
            paths.into(),
            Some(&dunce::canonicalize(src.join("cache")).unwrap()),
            mode,
            |p| events.lock().unwrap().push(p),
        )
        .unwrap();
        assert_eq!(result.files, 128);
        let dst = root.join("src (1)");
        assert!(!dst.join("cache").exists() && !dst.join("link").exists());
        assert!(src.join(".hidden").exists());
        for i in 0..128 {
            let file = format!("a/b/{i}");
            assert_eq!(fs::read_to_string(dst.join(&file)).unwrap(), i.to_string());
            assert_eq!(src.join(file).exists(), mode == ImportMode::Copy);
        }
        #[cfg(unix)]
        if mode == ImportMode::Move {
            assert_eq!(
                old,
                std::os::unix::fs::MetadataExt::ino(&fs::metadata(dst.join("a/b/1")).unwrap())
            );
        }
        let events = events.into_inner().unwrap();
        assert_eq!(events[0].done, 0);
        let end = events.last().unwrap();
        assert_eq!((end.done, end.total, end.phase), (128, 128, "import"));
        assert!(!end.current_name.is_empty());
    }
}

#[test]
fn rollback_both_scans_on_late_error() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let db = VaultDb::open(&root.join(".folio/test.db")).unwrap();
    fs::create_dir(root.join("folder")).unwrap();
    for p in ["folder/a", "folder/b"] {
        fs::write(root.join(p), "ok").unwrap();
    }
    db.conn.execute_batch("CREATE TRIGGER reject_second BEFORE INSERT ON assets WHEN (SELECT count(*) FROM assets)>0 BEGIN SELECT RAISE(ABORT,'full'); END;").unwrap();
    assert!(scan_import(
        root,
        &db,
        &["folder", "folder/a", "folder/b"].map(String::from).into()
    )
    .is_err());
    assert!(db.list_folder_tree().unwrap().is_empty());
    assert!(scan_vault(root, &db).is_err());
    assert!(db.list_assets().unwrap().is_empty());
    assert!(db.list_folder_tree().unwrap().is_empty());
}

#[test]
fn incremental_scan_enrich_skip_and_replace() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let file = root.join("image.png");
    let db_path = root.join(".folio/test.db");
    let db = VaultDb::open(&db_path).unwrap();
    fs::write(root.join("outside.txt"), "not imported").unwrap();
    image::RgbImage::from_fn(32, 16, |x, y| {
        image::Rgb([(x * 7) as u8, (y * 13) as u8, 0])
    })
    .save(&file)
    .unwrap();
    let mut work = scan_import(root, &db, &["image.png".to_string()].into()).unwrap();
    assert_eq!(db.list_assets().unwrap().len(), 1);
    let a = &work[0];
    assert_eq!((a.width, a.height), (Some(32), Some(16)));
    assert!(a.palette.is_empty());
    let id = a.id.clone();
    assert_eq!(
        crate::enrichment::pending(&db, &db.list_assets().unwrap())
            .unwrap()
            .len(),
        1
    );
    let mut stale = work.clone();
    std::thread::spawn(move || enrich(&VaultDb::open(&db_path).unwrap(), &mut work, |_| {}))
        .join()
        .unwrap()
        .unwrap();
    let palette = db.get_asset(&id).unwrap().unwrap().palette;
    assert_eq!(palette.len(), 8);
    assert!(crate::enrichment::pending(&db, &db.list_assets().unwrap())
        .unwrap()
        .is_empty());
    db.conn.execute_batch("UPDATE assets SET width=111,height=222; CREATE TRIGGER no_writes BEFORE UPDATE ON assets BEGIN SELECT RAISE(ABORT,'unexpected overwrite'); END;").unwrap();
    assert!(scan_vault(root, &db).unwrap().is_empty());
    let a = db.get_asset(&id).unwrap().unwrap();
    assert_eq!(
        (a.width, a.height, a.palette),
        (Some(111), Some(222), palette)
    );
    assert_eq!(db.list_assets().unwrap().len(), 2);
    db.conn.execute_batch("DROP TRIGGER no_writes").unwrap();
    image::RgbImage::new(12, 14).save(&file).unwrap();
    assert_eq!(scan_vault(root, &db).unwrap().len(), 1);
    enrich(&db, &mut stale, |_| {}).unwrap();
    let a = db.get_asset(&id).unwrap().unwrap();
    assert_eq!(a.width, Some(12));
    assert!(a.palette.is_empty());
}

#[test]
fn delete_modes() {
    assert_eq!(LocalDeleteMode::default(), LocalDeleteMode::Trash);
    delete_all(&[], LocalDeleteMode::Trash).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let mut paths = vec![];
    for i in 0..100 {
        let p = tmp.path().join(i.to_string());
        fs::write(&p, "data").unwrap();
        paths.push(p);
    }
    let folder = tmp.path().join("folder");
    fs::create_dir_all(folder.join("a/b")).unwrap();
    paths.push(folder);
    delete_all(&paths, LocalDeleteMode::Permanent).unwrap();
    assert!(paths.iter().all(|p| !p.exists()));
}

#[cfg(target_os = "linux")]
#[test]
fn cross_volume_move() {
    use std::os::unix::fs::MetadataExt;
    let tmp = tempfile::tempdir().unwrap();
    let Ok(other) = tempfile::tempdir_in("/dev/shm") else {
        return;
    };
    if tmp.path().metadata().unwrap().dev() == other.path().metadata().unwrap().dev() {
        return;
    }
    let src = tmp.path().join("test");
    fs::write(&src, "cross-volume").unwrap();
    import_tree(
        other.path(),
        other.path(),
        vec![src.to_string_lossy().into_owned()],
        None,
        ImportMode::Move,
        |_| {},
    )
    .unwrap();
    assert!(!src.exists());
    assert_eq!(
        fs::read_to_string(other.path().join("test")).unwrap(),
        "cross-volume"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn isolated_trash_batch() {
    // Isolate the freedesktop recycle bin in a subprocess, without changing other tests' environment.
    if std::env::var_os("FOLIO_TEST_BIN").is_none() {
        let tmp = tempfile::tempdir().unwrap();
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .env("XDG_DATA_HOME", tmp.path())
            .env("FOLIO_TEST_BIN", "1")
            .args(["--exact", "tests::isolated_trash_batch"])
            .output()
            .unwrap();
        assert!(
            child.status.success(),
            "{}",
            String::from_utf8_lossy(&child.stdout)
        );
        return;
    }
    let tmp = tempfile::tempdir_in(std::env::var_os("XDG_DATA_HOME").unwrap()).unwrap();
    let paths = ["folder", "file"].map(|s| tmp.path().join(s));
    fs::create_dir(&paths[0]).unwrap();
    fs::write(paths[0].join("a"), "keep").unwrap();
    fs::write(&paths[1], "keep").unwrap();
    delete_all(&paths, LocalDeleteMode::Trash).unwrap();
    assert!(paths.iter().all(|p| !p.exists()));
    let bin = tmp.path().parent().unwrap().join("Trash/files");
    assert_eq!(fs::read_to_string(bin.join("folder/a")).unwrap(), "keep");
    assert_eq!(fs::read_to_string(bin.join("file")).unwrap(), "keep");
}

#[test]
fn large_batch_roundtrip() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("material");
    let root = tmp.path().join("vault");
    let db = VaultDb::open(&root.join(".folio/test.db")).unwrap();
    fs::create_dir(&src).unwrap();
    for i in 0..500 {
        fs::write(src.join(format!("{i}.txt")), [7u8; 4096]).unwrap();
    }
    let start = std::time::Instant::now();
    let copied = import_tree(
        &root,
        &root,
        vec![src.to_string_lossy().into_owned()],
        None,
        ImportMode::Copy,
        |_| {},
    )
    .unwrap();
    let transfer = start.elapsed();
    scan_import(&root, &db, &copied.paths).unwrap();
    let assets = db.list_assets().unwrap();
    let index = start.elapsed() - transfer;
    assert_eq!(assets.len(), 500);
    let paths = assets
        .iter()
        .map(|a| std::path::PathBuf::from(&a.abs_path))
        .collect::<Vec<_>>();
    let start = std::time::Instant::now();
    delete_all(&paths, LocalDeleteMode::Permanent).unwrap();
    db.batch(|| db.delete_rows(&assets)).unwrap();
    let delete = start.elapsed();
    assert!(db.list_assets().unwrap().is_empty());
    eprintln!(
        "500 x 4 KiB: copy {transfer:?}, index + list {index:?}, permanent delete + SQL {delete:?}"
    );
}

#[test]
fn legacy_minute_fingerprint_preserves_palette() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let db = VaultDb::open(&root.join(".folio/test.db")).unwrap();
    image::RgbImage::new(5, 5)
        .save(root.join("image.png"))
        .unwrap();
    let mut tasks = scan_vault(root, &db).unwrap();
    enrich(&db, &mut tasks, |_| {}).unwrap();
    db.conn
        .execute_batch("UPDATE assets SET modified_at=substr(modified_at,1,16)")
        .unwrap();
    assert!(scan_vault(root, &db).unwrap().is_empty());
    assert!(db.list_asset_fingerprints().unwrap()["image.png"].3);
}
