use super::*;
use folio_core::models::{BoardEdge, BoardGroup, BoardNode};
fn library(root: &Path) -> Library {
    Library {
        root: root.into(),
        assets: vec![],
        folders: vec![],
        index: vec![],
    }
}
fn vault(root: &Path) -> VaultDb {
    fs::create_dir_all(root.join(".folio")).unwrap();
    VaultDb::open(&root.join(".folio/folio.db")).unwrap()
}
#[core::prelude::v1::test]
fn roundtrip_and_reimport() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("source");
    let db = vault(&root);
    let mut lib = library(&root);
    let png = root.join("photo.png");
    image::RgbaImage::from_pixel(5, 4, image::Rgba([1, 2, 3, 255])).save(&png)?;
    let mut asset = folio_core::scanner::scan_vault(&root, &db)
        .unwrap()
        .pop()
        .unwrap();
    asset.palette = vec!["#112233".into()];
    asset.note = "素材备注".into();
    asset.source_url = Some("https://example.org/a".into());
    let mut photo = external::item("image", String::new(), 5., 4.);
    photo.asset_id = Some(asset.id.clone());
    photo.flip_x = true;
    photo.flip_y = true;
    photo.grayscale = true;
    photo.crop_json = Some("{}".into());
    photo.grade_json = Some("{}".into());
    photo.depth_json = Some("{}".into());
    lib.assets.push(Arc::new(asset));
    let mut copy = photo.clone();
    copy.id = Uuid::new_v4().to_string();
    copy.x = 33.;
    let cache = tmp.path().join("cache");
    let staged = external::stage_prompt(&cache, &root, &fs::read(&png)?, "猫")?;
    let mut b = db.get_board_detail(db.create_board("画板".into())?)?;
    b.viewport_json = r#"{"x":12,"k":2}"#.into();
    b.global_grayscale = true;
    let mut node = BoardNode {
        use_annotations: true,
        id: "node".into(),
        provider_id: Some("provider".into()),
        model_label: "Model".into(),
        model_brand: "Brand".into(),
        ..Default::default()
    };
    b.defaults.provider_id = node.provider_id.clone();
    b.nodes.push(node.clone());
    node.id = staged.id.clone();
    b.recipes.push(node);
    b.groups.push(BoardGroup {
        id: "g".into(),
        name: "分组".into(),
        members: vec![photo.id.clone(), staged.id.clone()],
    });
    b.edges.push(BoardEdge {
        id: "e".into(),
        from: ItemOutput {
            item_id: photo.id.clone(),
        },
        to: NodeRefImageIn {
            node_id: staged.id.clone(),
        },
    });
    b.items = vec![
        photo,
        copy,
        staged,
        external::note("便签".into()),
        external::item("stroke", "墨迹".into(), 3., 4.),
    ];
    b.annotations.insert(
        b.items[2].id.clone(),
        vec![folio_core::db::annotations::Annotation {
            id: 1,
            bounds: [0.1, 0.2, 0.3, 0.5],
            text: "细节".into(),
        }],
    );
    db.save_board_state(b.clone())?;
    let file = tmp.path().join("test.FOL");
    assert!(is_fol(&file));
    assert_eq!(destination(&file), file);
    assert_eq!(destination(Path::new("场景.v1")), Path::new("场景.v1.fol"));
    assert_eq!(
        export(&file, b.clone(), |i| external::resolve_in(
            i,
            &lib,
            || Some(cache.clone())
        ))?,
        0
    );
    let mut zip = ZipArchive::new(File::open(&file)?)?;
    assert_eq!(zip.len(), 4);
    let portable: Board = read_json(&mut zip, "board.json")?;
    for i in &portable.items[..3] {
        assert!(i.asset_id.is_none() && i.note_text.is_empty());
    }
    let entries: Vec<Entry> = read_json(&mut zip, "assets.json")?;
    assert_eq!(entries[0].item_ids.len(), 2);
    assert_eq!(
        zip.by_name(&entries[0].archive_path)?.compression(),
        CompressionMethod::Stored
    );
    let other = tmp.path().join("other");
    let target = vault(&other);
    let dest = tmp.path().join("external");
    let pending = load(&file, &dest, &[])?;
    assert_eq!(pending.files.len(), 1);
    let (id, _) = commit(&target, pending, &HashSet::new())?;
    let new = target.get_board_detail(id)?;
    assert_ne!(new.id, b.id);
    assert_eq!(new.viewport_json, b.viewport_json);
    assert!(new.global_grayscale);
    assert!(new.items.iter().all(|i| i.asset_id.is_none()));
    assert!(target.list_assets().unwrap().is_empty());
    let a = external::resolve_in(&new.items[0], &library(&other), || Some(dest.clone())).unwrap();
    assert_eq!(fs::read(&a.abs_path)?, fs::read(png)?);
    assert_eq!(a.palette, ["#112233"]);
    assert_eq!(a.note, "素材备注");
    assert_eq!(a.source_url.as_deref(), Some("https://example.org/a"));
    assert_eq!(
        external::stored_prompt(&new.items[2]).as_deref(),
        Some("猫")
    );
    assert_eq!(
        new.annotations[&new.items[2].id],
        b.annotations[&b.items[2].id]
    );
    assert!(!new.annotations.contains_key(&b.items[2].id));
    assert_eq!(new.items[3].note_text, "便签");
    assert_eq!(new.items[4].note_text, "墨迹");
    let mut expected = b.items[0].clone();
    expected.id = new.items[0].id.clone();
    expected.asset_id = None;
    expected.note_text = new.items[0].note_text.clone();
    assert_eq!(new.items[0], expected);
    assert_eq!(
        new.groups[0].members,
        [new.items[0].id.clone(), new.items[2].id.clone()]
    );
    assert_eq!(
        new.edges[0].from,
        ItemOutput {
            item_id: new.items[0].id.clone()
        }
    );
    assert_eq!(
        new.edges[0].to,
        NodeRefImageIn {
            node_id: new.items[2].id.clone()
        }
    );
    assert_eq!(new.recipes[0].id, new.items[2].id);
    assert!(new.defaults.provider_id.is_none());
    for n in new.nodes.iter().chain(&new.recipes) {
        assert!(n.use_annotations);
        assert!(n.provider_id.is_none());
        assert_eq!(n.model_label, "Model");
        assert_eq!(n.model_brand, "Brand");
    }
    let mut wrong = (*lib.assets[0]).clone();
    wrong.id = "unrelated".into();
    let other_path = tmp.path().join("other.png");
    fs::write(&other_path, vec![0; wrong.size_bytes as usize])?;
    wrong.abs_path = other_path.to_string_lossy().into();
    let mut missing = wrong.clone();
    missing.abs_path = tmp.path().join("deleted.png").to_string_lossy().into();
    let pending = load(
        &file,
        &dest,
        &[lib.assets[0].clone(), Arc::new(wrong), Arc::new(missing)],
    )?;
    assert!(pending.files.is_empty());
    let (id, name) = commit(&db, pending, &HashSet::from(["provider".into()]))?;
    assert_eq!(name, "画板 (2)");
    let reused = db.get_board_detail(id)?;
    assert_eq!(reused.nodes, b.nodes);
    assert_eq!(reused.items.len(), 5);
    assert!(
        reused.items[..3]
            .iter()
            .all(|i| i.asset_id == b.items[0].asset_id)
    );
    assert_eq!(db.get_board_detail(b.id.clone())?.items, b.items);
    drop(zip);
    let original = fs::read(&file)?;
    let count = fs::read_dir(tmp.path())?.count();
    let mut invalid = (*lib.assets[0]).clone();
    invalid.abs_path = tmp.path().to_string_lossy().into_owned();
    assert!(export(&file, b, |_| Some(Arc::new(invalid.clone()))).is_err());
    assert_eq!(fs::read(file)?, original);
    assert_eq!(fs::read_dir(tmp.path())?.count(), count);
    Ok(())
}
#[core::prelude::v1::test]
fn reject_invalid_archives() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("bad.fol");
    fs::write(&path, b"bad zip")?;
    assert!(load(&path, tmp.path(), &[]).is_err());
    for (format, version, evil) in [
        ("other", 2, false),
        ("folio-board", 1, false),
        ("folio-board", 2, true),
    ] {
        let mut f = File::create(&path)?;
        let mut z = ZipWriter::new(&mut f);
        put(
            &mut z,
            "manifest.json",
            &json!({"format":format,"schema_version":version,"board_name":"A","item_count":0,"media_count":0,"missing_count":0,"exported_at":0,"app_version":"0.6.17"}),
        )?;
        put(
            &mut z,
            "board.json",
            &json!({"id":"a","name":"A","viewport_json":"{}","global_grayscale":false,"items":[]}),
        )?;
        put(&mut z, "assets.json", &json!([]))?;
        if evil {
            put(&mut z, "../evil.png", &json!(1))?;
        }
        z.finish()?;
        let err = load(&path, tmp.path(), &[]).err().unwrap().to_string();
        assert!(
            err.contains(if evil { "非法媒体" } else { "版本" }),
            "{err}"
        );
    }
    Ok(())
}
#[core::prelude::v1::test]
fn missing_and_corrupt_media() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let db = vault(tmp.path());
    let mut b = db.get_board_detail(db.create_board("A".into())?)?;
    let path = tmp.path().join("asset.pdf");
    fs::write(&path, b"unique-original")?;
    let asset = Arc::new(media::local_record(
        &path,
        "asset.pdf".into(),
        "doc",
        "PDF".into(),
        15,
    ));
    b.items.push(external::item("doc", String::new(), 1., 1.));
    b.items.push(external::item("audio", String::new(), 2., 2.));
    let file = tmp.path().join("test.fol");
    assert_eq!(
        export(&file, b, |i| (i.kind == "doc").then(|| asset.clone()))?,
        1
    );
    let dir = tmp.path().join("cache");
    let pending = load(&file, &dir, &[])?;
    assert_eq!(pending.missing, 1);
    assert_eq!(pending.files.len(), 1);
    drop(pending);
    let mut data = fs::read(&file)?;
    let pos = data
        .windows(15)
        .position(|s| s == b"unique-original")
        .unwrap();
    data[pos] ^= 1;
    fs::write(&file, data)?;
    assert!(load(&file, &dir, &[]).is_err());
    assert_eq!(fs::read_dir(&dir)?.count(), 0);
    Ok(())
}

#[core::prelude::v1::test]
fn every_media_kind_can_be_added_later() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let source = tmp.path().join("source");
    let db = vault(&source);
    let mut b = db.get_board_detail(db.create_board("媒体".into())?)?;
    let mut lib = library(&source);
    for ext in ["png", "mp4", "pdf", "mp3", "glb", "psd"] {
        let name = format!("原件.{ext}");
        let path = source.join(&name);
        fs::write(&path, ext.as_bytes())?;
        let (kind, format) = folio_core::scanner::classify_extension(ext);
        let mut asset = media::local_record(&path, name, kind, format, 3);
        asset.id = Uuid::new_v4().to_string();
        asset.note = "备注".into();
        asset.source_url = Some("https://example.org/file".into());
        asset.duration_sec = Some(8.5);
        asset.fps = Some("30".into());
        asset.codec = Some("codec".into());
        let mut item = external::item(kind, String::new(), 1., 1.);
        item.asset_id = Some(asset.id.clone());
        lib.assets.push(Arc::new(asset));
        b.items.push(item);
    }
    let file = tmp.path().join("media.fol");
    export(&file, b, |i| external::resolve(i, &lib))?;
    let dest = tmp.path().join("dest");
    let db = vault(&dest);
    let dir = tmp.path().join("cache");
    let pending = load(&file, &dir, &[])?;
    let (id, _) = commit(&db, pending, &HashSet::new())?;
    let b = db.get_board_detail(id)?;
    let mut jobs = vec![];
    for (i, original) in b.items.iter().zip(&lib.assets) {
        let a = external::resolve_in(i, &library(&dest), || Some(dir.clone())).unwrap();
        assert_eq!(a.name, original.name);
        assert_eq!(a.file_type, original.file_type);
        assert_eq!(a.duration_sec, Some(8.5));
        assert_eq!(a.fps.as_deref(), Some("30"));
        assert_eq!(a.codec.as_deref(), Some("codec"));
        jobs.push((
            i.id.clone(),
            PathBuf::from(&a.abs_path),
            a.name.clone(),
            external::import_note(&b, i, &a),
            a.palette.clone(),
        ));
    }
    assert!(db.list_assets().unwrap().is_empty());
    let links = backend::import_board_files(&dest, &db, jobs, |_| {}).unwrap();
    assert_eq!(links.len(), 6);
    for (_, id) in links {
        let a = db.get_asset(&id).unwrap().unwrap();
        assert!(a.note.contains("备注") && a.note.contains("原图 https://example.org/file"));
        assert_eq!(fs::read(&a.abs_path)?, fs::read(source.join(&a.name))?);
    }
    Ok(())
}

#[core::prelude::v1::test]
fn reject_unsafe_names_and_credentials() {
    for url in [
        "file:///tmp/a",
        "https://u:pw@example.org/a",
        "https://example.org/?API_KEY=x",
        "https://example.org/?access_token=x",
    ] {
        assert!(!public_source(url))
    }
    for ext in "exe bat cmd com msi ps1 vbs js wsf scr lnk dll pif hta reg jar".split_whitespace() {
        assert_eq!(
            cache_extension(&format!("x.{}", ext.to_uppercase()), "doc"),
            "blob"
        );
    }
    for name in ["x.pdf:stream", "noext", "test.srt"] {
        assert_eq!(cache_extension(name, "doc"), "blob")
    }
    assert!(transfer(io::empty(), io::sink(), FILE_LIMIT + 1).is_err());
    assert!(transfer(&b"extra"[..], io::sink(), 4).is_err());
}

#[core::prelude::v1::test]
fn export_uses_real_media_when_display_metadata_is_stale() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let db = vault(tmp.path());
    let mut b = db.get_board_detail(db.create_board("中文画布".into())?)?;
    let mut lib = library(tmp.path());
    for (name, label, old, kind) in [
        ("原图.png", "示意图", "image", "image"),
        ("声音.opus", "声音.opus", "doc", "audio"),
    ] {
        let path = tmp.path().join(name);
        fs::write(&path, name.as_bytes())?;
        let mut a =
            media::local_record(&path, label.into(), kind, String::new(), name.len() as u64);
        a.id = Uuid::new_v4().to_string();
        let mut i = external::item(old, String::new(), 1., 1.);
        i.asset_id = Some(a.id.clone());
        b.items.push(i);
        lib.assets.push(Arc::new(a));
    }
    let file = tmp.path().join("中文画布.fol");
    assert_eq!(export(&file, b, |i| external::resolve(i, &lib))?, 0);
    let pending = load(&file, &tmp.path().join("cache"), &[])?;
    assert_eq!(pending.files.len(), 2);
    assert_eq!(pending.board.items[1].kind, "audio");
    Ok(())
}

#[core::prelude::v1::test]
fn saved_path_keeps_versions_and_requires_explicit_overwrite() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let db = vault(tmp.path());
    let b = db.get_board_detail(db.create_board("草稿".into())?)?;
    let target = tmp.path().join("草稿.v2.fol");
    let selected = tmp.path().join("草稿.v2");
    export(&selected, b.clone(), |_| None)?;
    assert!(target.is_file());
    fs::write(&target, b"old")?;
    assert!(export(&selected, b.clone(), |_| None).is_err());
    assert_eq!(fs::read(&target)?, b"old");
    export(&target, b, |_| None)?;
    let pending = load(&target, &tmp.path().join("cache"), &[])?;
    assert_eq!(pending.board.name, "草稿");
    assert_eq!(pending.missing, 0);
    Ok(())
}

#[core::prelude::v1::test]
fn failed_publish_cleans_temp_and_identifies_failure() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let db = vault(tmp.path());
    let b = db.get_board_detail(db.create_board("草稿".into())?)?;
    let target = tmp.path().join("目录.fol");
    fs::create_dir(&target)?;
    let before = fs::read_dir(tmp.path())?.count();
    let err = export(&target, b, |_| None).unwrap_err();
    assert!(err.to_string().contains("无法保存工程"));
    assert!(target.is_dir());
    assert_eq!(before, fs::read_dir(tmp.path())?.count());
    Ok(())
}

#[core::prelude::v1::test]
fn names_are_metadata_and_bytes_determine_cache_files() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let db = vault(root);
    let mut board = db.get_board_detail(db.create_board("场景.v1".into())?)?;
    let mut lib = library(root);
    let pixels = image::RgbaImage::from_pixel(3, 2, image::Rgba([8, 9, 10, 255]));
    let cases = [
        ("clip_no_ext", "概念图:01?测试/草稿", "png"),
        ("photo.jfif", "NUL.png", "webp"),
        ("notes.epub", "notes.epub", "blob"),
        ("rawdata", "evil.exe", "blob"),
        ("file1", "CON", "blob"),
        ("file2", "a:b?c*", "blob"),
        ("file3", "trailing. ", "blob"),
        ("file4", r"..\foo|bar", "blob"),
    ];
    for (disk, name, ext) in cases {
        let path = root.join(disk);
        let kind = if ext == "blob" {
            fs::write(&path, disk)?;
            "doc"
        } else {
            pixels.save_with_format(&path, image::ImageFormat::from_extension(ext).unwrap())?;
            "image"
        };
        let mut a = media::local_record(
            &path,
            name.into(),
            kind,
            String::new(),
            path.metadata()?.len(),
        );
        if disk == "clip_no_ext" {
            a.file_type.clear()
        }
        let mut item = external::item(kind, String::new(), 1., 1.);
        item.asset_id = Some(a.id.clone());
        lib.assets.push(Arc::new(a));
        board.items.push(item);
    }
    let path = root.join("test.fol");
    assert_eq!(export(&path, board, |i| external::resolve(i, &lib))?, 0);
    let mut z = ZipArchive::new(File::open(&path)?)?;
    assert_eq!(
        read_json::<Manifest>(&mut z, "manifest.json")?.schema_version,
        2
    );
    assert_eq!(z.len(), cases.len() + 3);
    for idx in 0..z.len() {
        let f = z.by_index(idx)?;
        assert!(
            matches!(f.name(), "manifest.json" | "board.json" | "assets.json")
                || blob_path(f.name())
        );
        assert_eq!(f.compression(), CompressionMethod::Stored);
    }
    let disguised = root.join("png.blob");
    fs::copy(root.join("clip_no_ext"), &disguised)?;
    assert_eq!(
        media::Effects::default().original(disguised.to_str().unwrap())?,
        pixels
    );
    let cache = root.join("cache");
    let pending = load(&path, &cache, &[])?;
    let dest = root.join("dest");
    let target = vault(&dest);
    let mut jobs = vec![];
    for (i, (disk, name, ext)) in pending.board.items.iter().zip(cases) {
        let a = external::resolve_in(i, &library(&dest), || Some(cache.clone())).unwrap();
        assert_eq!(a.name, name);
        assert!(a.abs_path.ends_with(&format!(".{ext}")));
        assert_eq!(fs::read(&a.abs_path)?, fs::read(root.join(disk))?);
        if ext != "blob" {
            assert_eq!(a.format, ext.to_uppercase());
            assert_eq!(media::Effects::default().original(&a.abs_path)?, pixels);
        } else {
            assert_eq!(a.format, "FILE")
        }
        jobs.push((
            i.id.clone(),
            PathBuf::from(&a.abs_path),
            a.name.clone(),
            String::new(),
            vec![],
        ));
    }
    assert!(target.list_assets().unwrap().is_empty());
    let links = backend::import_board_files(&dest, &target, jobs, |_| {}).unwrap();
    assert_eq!(links.len(), cases.len());
    for ((_, id), (_, _, ext)) in links.iter().zip(cases) {
        let a = target.get_asset(id).unwrap().unwrap();
        assert_eq!(Path::new(&a.abs_path).parent(), Some(dest.as_path()));
        assert!(
            a.name
                .ends_with(&format!(".{}", if ext == "blob" { "bin" } else { ext }))
        );
    }
    let mut local = (*lib.assets[0]).clone();
    let other = root.join("different.xyz");
    fs::copy(&local.abs_path, &other)?;
    local.abs_path = other.to_string_lossy().into();
    lib.assets[0] = Arc::new(local);
    let reused = load(&path, &cache, &lib.assets)?;
    assert!(reused.files.is_empty());
    assert!(reused.board.items.iter().all(|i| i.asset_id.is_some()));
    Ok(())
}

#[core::prelude::v1::test]
fn reject_forged_blob_with_valid_zip_checksum() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let db = vault(root);
    let mut board = db.get_board_detail(db.create_board("A".into())?)?;
    board
        .items
        .push(external::item("doc", String::new(), 1., 1.));
    let src = root.join("raw");
    fs::write(&src, b"good")?;
    let file = root.join("good.fol");
    export(&file, board, |_| {
        Some(Arc::new(media::local_record(
            &src,
            "".into(),
            "doc",
            "".into(),
            4,
        )))
    })?;
    let mut original = ZipArchive::new(File::open(file)?)?;
    let entries: Vec<Entry> = read_json(&mut original, "assets.json")?;
    assert_eq!(entries[0].name, "raw");
    let blob = &entries[0].archive_path;
    let path = root.join("bad.fol");
    for (member, method, message) in [
        (blob.clone(), CompressionMethod::Stored, "媒体校验失败"),
        (blob.clone(), CompressionMethod::Deflated, "非法媒体条目"),
        (
            format!("{blob}.jpg"),
            CompressionMethod::Stored,
            "非法媒体条目",
        ),
        (
            "blobs/../foo".into(),
            CompressionMethod::Stored,
            "非法媒体条目",
        ),
    ] {
        let mut z = ZipWriter::new(File::create(&path)?);
        for name in ["manifest.json", "board.json", "assets.json"] {
            z.raw_copy_file(original.by_name(name)?)?;
        }
        z.start_file(
            member,
            SimpleFileOptions::default().compression_method(method),
        )?;
        z.write_all(b"evil")?;
        drop(z.finish()?);
        let error = load(&path, root, &[]).err().unwrap();
        assert!(error.to_string().contains(message), "{error}");
    }
    Ok(())
}

#[core::prelude::v1::test]
fn oversized_manifest_is_rejected_before_reading() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("huge.fol");
    let mut z = ZipWriter::new(File::create(&path)?);
    for name in ["manifest.json", "board.json", "assets.json"] {
        z.start_file(
            name,
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
        )?;
    }
    drop(z.finish()?);
    // Advertise a large uncompressed size in the first central directory entry.
    let mut data = fs::read(&path)?;
    let offset = data.windows(4).position(|s| s == b"PK\x01\x02").unwrap() + 24;
    data[offset..offset + 4].copy_from_slice(&(JSON_LIMIT as u32 + 1).to_le_bytes());
    fs::write(&path, data)?;
    assert!(
        load(&path, tmp.path(), &[])
            .err()
            .unwrap()
            .to_string()
            .contains("画布数据过大")
    );
    Ok(())
}
