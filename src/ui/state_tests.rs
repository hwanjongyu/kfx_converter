use super::*;

fn write_minimal_epub(path: &Path, title: &str, author: &str) {
    use std::io::Write;
    let file = std::fs::File::create(path).expect("Create minimal epub");
    let mut zip = zip::ZipWriter::new(file);
    let opts =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);

    zip.start_file("mimetype", opts).unwrap();
    zip.write_all(b"application/epub+zip").unwrap();

    zip.start_file("META-INF/container.xml", opts).unwrap();
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#,
    )
    .unwrap();

    let opf = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title>{title}</dc:title>
    <dc:creator>{author}</dc:creator>
    <dc:language>en</dc:language>
  </metadata>
  <manifest/>
  <spine/>
</package>"#
    );
    zip.start_file("OEBPS/content.opf", opts).unwrap();
    zip.write_all(opf.as_bytes()).unwrap();
    zip.finish().unwrap();
}

#[test]
fn test_detect_kindle_device_and_load_files() {
    // 1. Disconnected mapping yields default status
    let disconnected = device_status_from_info(None);
    assert!(!disconnected.connected);
    assert!(disconnected.path.is_none());
    assert!(disconnected.root_path.is_none());

    // 2. Deterministic TempDir mock Kindle with top-level, author subfolder, depth-3 subfolder,
    //    companion .sdr Word Wise sidecar, depth-4 exclusion, and Unix symlink exclusion
    let temp_dir = tempfile::tempdir().expect("Create mock Kindle temp dir");
    let root = temp_dir.path();
    let docs_dir = root.join("documents");
    let sys_dir = root.join("system");
    let author_dir = docs_dir.join("Frank Herbert");
    let depth3_dir = docs_dir.join("Level1").join("Level2").join("Level3");
    let depth4_dir = depth3_dir.join("Level4");
    let top_sdr = docs_dir.join("TopBook.sdr");

    std::fs::create_dir_all(&sys_dir).unwrap();
    std::fs::create_dir_all(&author_dir).unwrap();
    std::fs::create_dir_all(&depth4_dir).unwrap();
    std::fs::create_dir_all(&top_sdr).unwrap();

    std::fs::write(sys_dir.join("version.txt"), "Kindle 5.16.21").unwrap();
    std::fs::write(docs_dir.join("TopBook.kfx"), b"CONT top").unwrap();
    std::fs::write(top_sdr.join("LanguageLayer.en.B00TOP.kll"), b"kll db").unwrap();
    std::fs::write(author_dir.join("SubBook.kfx"), b"CONT sub").unwrap();
    std::fs::write(depth3_dir.join("DepthThree.kfx"), b"CONT d3").unwrap();
    std::fs::write(depth4_dir.join("TooDeep.kfx"), b"CONT d4").unwrap();
    std::fs::write(docs_dir.join("LegacyBook.azw3"), b"MOBI").unwrap();

    #[cfg(unix)]
    {
        let outside = tempfile::tempdir().expect("Create outside dir");
        let outside_kfx = outside.path().join("SymlinkTarget.kfx");
        std::fs::write(&outside_kfx, b"CONT outside").unwrap();
        std::os::unix::fs::symlink(&outside_kfx, docs_dir.join("LinkedBook.kfx")).unwrap();
        std::os::unix::fs::symlink(outside.path(), docs_dir.join("LinkedDir")).unwrap();

        let stems_with_symlinks = collect_device_kfx_stems(&docs_dir);
        assert!(!stems_with_symlinks.contains("linkedbook"));
        assert!(!stems_with_symlinks.contains("symlinktarget"));
    }

    let (used_gb, total_gb) =
        kfx_converter::KindleSync::get_storage_stats(root).unwrap_or((0.0, 0.0));
    assert!(
        total_gb > 0.0,
        "Mock Kindle temp filesystem must report > 0 GB"
    );
    assert!(used_gb >= 0.0);

    let info = kfx_converter::sync::KindleDeviceInfo {
        root: root.to_path_buf(),
        documents_dir: docs_dir.clone(),
        model_name: kfx_converter::KindleSync::resolve_model_name(root, "Kindle Paperwhite"),
        used_gb,
        total_gb,
    };
    let device = device_status_from_info(Some(info));
    assert!(device.connected);
    assert_eq!(device.path.as_deref(), Some(docs_dir.as_path()));
    assert_eq!(device.root_path.as_deref(), Some(root));
    assert!(device.model.starts_with("Kindle"));
    assert!(device.total_gb > 0.0);

    let files = load_device_files(&device);
    assert_eq!(files.len(), 4);
    let top = files.iter().find(|f| f.name == "TopBook.kfx").unwrap();
    assert!(top.has_sdr);
    assert!(top.has_word_wise);
    let sub = files.iter().find(|f| f.name == "SubBook.kfx").unwrap();
    assert_eq!(sub.author, "Frank Herbert");
    assert!(files.iter().any(|f| f.name == "DepthThree.kfx"));
    assert!(!files.iter().any(|f| f.name == "TooDeep.kfx"));

    let stems = collect_device_kfx_stems(&docs_dir);
    assert!(stems.contains("topbook"));
    assert!(stems.contains("subbook"));
    assert!(stems.contains("depththree"));
    assert!(!stems.contains("toodeep"));
    assert!(!stems.contains("legacybook"));
}

#[test]
fn test_scan_local_epub_matches_subfolder_and_sanitized_raw_stem() {
    let temp_dir = tempfile::tempdir().expect("Create temp dir");
    let epub_dir = temp_dir.path().join("epubs");
    let doc_dir = temp_dir.path().join("kindle").join("documents");
    let author_dir = doc_dir.join("Isaac Asimov");
    std::fs::create_dir_all(&epub_dir).unwrap();
    std::fs::create_dir_all(&author_dir).unwrap();

    // Device holds sanitized .kfx inside an author subfolder (depth 1)
    std::fs::write(author_dir.join("Book_Part 1.kfx"), b"CONT").unwrap();
    // Local EPUB has a filename stem ("Book..Part 1") that sanitizes to "Book_Part 1"
    // while its OPF <dc:title> is completely different so only sanitized_stem_lower matches.
    write_minimal_epub(
        &epub_dir.join("Book..Part 1.epub"),
        "Completely Different Metadata Title",
        "Isaac Asimov",
    );
    write_minimal_epub(
        &epub_dir.join("NotSynced.epub"),
        "Not Synced Title",
        "Isaac Asimov",
    );

    #[cfg(unix)]
    {
        // On Unix, also verify colon sanitization ("Book: Part 1.epub" -> "Book_ Part 1.kfx")
        std::fs::write(author_dir.join("Book_ Part 1.kfx"), b"CONT").unwrap();
        write_minimal_epub(
            &epub_dir.join("Book: Part 1.epub"),
            "Another Distinct Title",
            "Isaac Asimov",
        );
    }

    let dev = DeviceStatus {
        connected: true,
        model: "Kindle Paperwhite".into(),
        path: Some(doc_dir),
        root_path: Some(temp_dir.path().join("kindle")),
        used_gb: 1.0,
        total_gb: 16.0,
    };

    let items = scan_local_epub_directory_with_progress(&epub_dir, false, &dev, None, None);
    let dot_item = items
        .iter()
        .find(|i| i.filename == "Book..Part 1.epub")
        .unwrap();
    assert_eq!(dot_item.title, "Completely Different Metadata Title");
    assert_eq!(dot_item.status, LocalEpubStatus::OnDevice);

    let unsynced = items
        .iter()
        .find(|i| i.filename == "NotSynced.epub")
        .unwrap();
    assert_eq!(unsynced.status, LocalEpubStatus::Unconverted);

    #[cfg(unix)]
    {
        let colon_item = items
            .iter()
            .find(|i| i.filename == "Book: Part 1.epub")
            .unwrap();
        assert_eq!(colon_item.title, "Another Distinct Title");
        assert_eq!(colon_item.status, LocalEpubStatus::OnDevice);
    }
}

#[test]
fn test_load_and_delete_device_files_with_word_wise_sdr() {
    let temp_dir = tempfile::tempdir().expect("Create temp dir");
    let docs_dir = temp_dir.path().join("documents");
    std::fs::create_dir_all(&docs_dir).expect("Create documents dir");

    let book_path = docs_dir.join("TestBook.kfx");
    std::fs::write(&book_path, b"dummy kfx data").expect("Write test kfx");

    let sdr_path = docs_dir.join("TestBook.sdr");
    std::fs::create_dir_all(&sdr_path).expect("Create test sdr dir");
    std::fs::write(
        sdr_path.join("LanguageLayer.en.B00TEST.kll"),
        b"dummy kll db",
    )
    .expect("Write test kll");

    let dev = DeviceStatus {
        connected: true,
        model: "Kindle Scribe".to_string(),
        path: Some(docs_dir.clone()),
        root_path: Some(temp_dir.path().to_path_buf()),
        used_gb: 1.0,
        total_gb: 16.0,
    };

    let files = load_device_files(&dev);
    assert_eq!(files.len(), 1);
    let f = &files[0];
    assert_eq!(f.name, "TestBook.kfx");
    assert_eq!(f.format, "KFX");
    assert!(f.has_sdr);
    assert!(f.has_word_wise);

    // Test delete_device_file with root confinement
    delete_device_file(dev.path.as_deref(), f).expect("Delete device file within allowed root");
    assert!(!book_path.exists());
    assert!(!sdr_path.exists());

    // Test delete_device_file rejects files outside allowed root
    let outside_temp = tempfile::tempdir().expect("Create outside temp dir");
    let outside_book = outside_temp.path().join("OutsideBook.kfx");
    std::fs::write(&outside_book, b"dummy outside content").expect("Write outside book");
    let outside_f = KindleFile {
        name: "OutsideBook.kfx".into(),
        title: "OutsideBook".into(),
        author: "".into(),
        format: "KFX".into(),
        size_formatted: "1 KB".into(),
        size_bytes: 20,
        modified: "".into(),
        modified_timestamp: 0,
        full_path: outside_book.clone(),
        has_word_wise: false,
        has_sdr: false,
    };
    let err_res = delete_device_file(dev.path.as_deref(), &outside_f);
    assert!(
        err_res.is_err(),
        "Must reject deletion outside allowed_root"
    );
    assert!(outside_book.exists(), "Outside file must not be deleted");

    let files_after = load_device_files(&dev);
    assert_eq!(files_after.len(), 0);
}

#[test]
fn test_load_device_files_recursive_author_subfolders() {
    let temp_dir = tempfile::tempdir().expect("Create temp dir");
    let docs_dir = temp_dir.path().join("documents");
    let author_dir = docs_dir.join("Brandon Sanderson");
    let nested_sdr = author_dir.join("WayOfKings.sdr");
    std::fs::create_dir_all(&nested_sdr).expect("Create author and sdr dir");

    let book1 = author_dir.join("WayOfKings.azw3");
    std::fs::write(&book1, b"azw3 content").expect("Write nested azw3");
    std::fs::write(nested_sdr.join("LanguageLayer.en.B00WAY.kll"), b"kll db").expect("Write kll");

    let store_dir = docs_dir.join("Downloads").join("Items01");
    std::fs::create_dir_all(&store_dir).expect("Create store dir");
    let book2 = store_dir.join("StoreItem.kfx");
    std::fs::write(&book2, b"kfx content").expect("Write store kfx");

    let dev = DeviceStatus {
        connected: true,
        model: "Kindle Paperwhite".to_string(),
        path: Some(docs_dir),
        root_path: Some(temp_dir.path().to_path_buf()),
        used_gb: 2.5,
        total_gb: 16.0,
    };

    let files = load_device_files(&dev);
    assert_eq!(files.len(), 2);

    let way_of_kings = files.iter().find(|f| f.name == "WayOfKings.azw3").unwrap();
    assert_eq!(way_of_kings.format, "AZW3");
    assert_eq!(way_of_kings.author, "Brandon Sanderson");
    assert_eq!(way_of_kings.title, "WayOfKings");
    assert!(way_of_kings.has_sdr);
    assert!(way_of_kings.has_word_wise);

    let store_item = files.iter().find(|f| f.name == "StoreItem.kfx").unwrap();
    assert_eq!(store_item.format, "KFX");
    assert_eq!(store_item.author, "Unknown");
    assert_eq!(store_item.title, "StoreItem");
    assert!(!store_item.has_sdr);
    assert!(!store_item.has_word_wise);
}

#[test]
fn test_scan_local_epub_directory_and_status() {
    let temp_dir = tempfile::tempdir().expect("Create temp dir");
    let epub_dir = temp_dir.path().join("my_epubs");
    let sub_dir = epub_dir.join("sci_fi");
    std::fs::create_dir_all(&sub_dir).expect("Create sub dir");

    let epub1 = epub_dir.join("BookOne.epub");
    std::fs::write(&epub1, b"PK\x03\x04dummy epub 1").expect("Write epub1");

    let epub2 = sub_dir.join("BookTwo.epub");
    std::fs::write(&epub2, b"PK\x03\x04dummy epub 2").expect("Write epub2");

    // Create a local .kfx for BookOne to test ConvertedLocal status
    let kfx1 = epub_dir.join("BookOne.kfx");
    std::fs::write(&kfx1, b"CONT dummy").expect("Write kfx1");

    let dummy_dev = DeviceStatus::default();

    // 1. Recursive scan = true
    let items_rec = scan_local_epub_directory(&epub_dir, true, &dummy_dev);
    assert_eq!(items_rec.len(), 2);

    let item1 = items_rec
        .iter()
        .find(|i| i.filename == "BookOne.epub")
        .unwrap();
    assert_eq!(item1.status, LocalEpubStatus::ConvertedLocal);

    let item2 = items_rec
        .iter()
        .find(|i| i.filename == "BookTwo.epub")
        .unwrap();
    assert_eq!(item2.status, LocalEpubStatus::Unconverted);

    // 2. Recursive scan = false
    let items_flat = scan_local_epub_directory(&epub_dir, false, &dummy_dev);
    assert_eq!(items_flat.len(), 1);
    assert_eq!(items_flat[0].filename, "BookOne.epub");
}

#[test]
fn test_batch_progress_state_and_processing_status() {
    let mut bp = BatchProgressState {
        total_tasks: 10,
        completed_tasks: 3,
        failed_tasks: 1,
        active_tasks: 2,
        current_filename: "Originals.epub".into(),
        current_stage: "Packaging KFX".into(),
        is_sync: true,
        is_cancelled: false,
    };

    // Area 4 approved update: failed_tasks are included in overall_progress numerator
    assert_eq!(bp.overall_percentage(), 40);
    assert!((bp.overall_progress() - 0.4).abs() < 1e-5);

    bp.completed_tasks = 9;
    assert_eq!(bp.overall_percentage(), 100);
    assert!((bp.overall_progress() - 1.0).abs() < 1e-5);

    let empty_bp = BatchProgressState::default();
    assert_eq!(empty_bp.overall_progress(), 0.0);

    let proc_status = LocalEpubStatus::Processing {
        stage: "Ingesting EPUB".into(),
        progress: 15,
    };
    assert!(matches!(
        proc_status,
        LocalEpubStatus::Processing { progress: 15, .. }
    ));
}

#[test]
fn test_sorted_and_filtered_indices() {
    let mut state = LocalFolderState {
        items: vec![
            LocalEpubItem {
                id: 1,
                path: PathBuf::from("/books/Zeta.epub"),
                canonical_path: PathBuf::from("/books/Zeta.epub"),
                filename: "Zeta.epub".into(),
                title: "Zeta Book".into(),
                author: "Brandon Sanderson".into(),
                file_size_bytes: 5_000_000,
                file_size_str: "5.0 MB".into(),
                modified_timestamp: 100,
                modified_str: "100s ago".into(),
                is_selected: false,
                status: LocalEpubStatus::ConvertedLocal,
            },
            LocalEpubItem {
                id: 2,
                path: PathBuf::from("/books/Alpha.epub"),
                canonical_path: PathBuf::from("/books/Alpha.epub"),
                filename: "Alpha.epub".into(),
                title: "Alpha Book".into(),
                author: "Arthur Conan Doyle".into(),
                file_size_bytes: 1_000_000,
                file_size_str: "1.0 MB".into(),
                modified_timestamp: 300,
                modified_str: "300s ago".into(),
                is_selected: false,
                status: LocalEpubStatus::Unconverted,
            },
            LocalEpubItem {
                id: 3,
                path: PathBuf::from("/books/Beta.epub"),
                canonical_path: PathBuf::from("/books/Beta.epub"),
                filename: "Beta.epub".into(),
                title: "Beta Book".into(),
                author: "Unknown".into(),
                file_size_bytes: 10_000_000,
                file_size_str: "10.0 MB".into(),
                modified_timestamp: 200,
                modified_str: "200s ago".into(),
                is_selected: false,
                status: LocalEpubStatus::OnDevice,
            },
        ],
        ..Default::default()
    };

    // 1. Sort by Title Ascending (Alpha -> Beta -> Zeta)
    state.sort_field = EpubSortField::Title;
    state.sort_direction = SortDirection::Ascending;
    let sorted = state.sorted_and_filtered_indices();
    assert_eq!(sorted, vec![1, 2, 0]); // Alpha (idx 1), Beta (idx 2), Zeta (idx 0)

    // 2. Sort by Title Descending (Zeta -> Beta -> Alpha)
    state.sort_direction = SortDirection::Descending;
    let sorted_desc = state.sorted_and_filtered_indices();
    assert_eq!(sorted_desc, vec![0, 2, 1]);

    // 3. Sort by Author Ascending (Arthur -> Brandon -> Unknown at end)
    state.sort_field = EpubSortField::Author;
    state.sort_direction = SortDirection::Ascending;
    let sorted_author = state.sorted_and_filtered_indices();
    assert_eq!(sorted_author, vec![1, 0, 2]);

    // 4. Sort by FileSize Descending (Beta 10MB -> Zeta 5MB -> Alpha 1MB)
    state.sort_field = EpubSortField::FileSize;
    state.sort_direction = SortDirection::Descending;
    let sorted_size = state.sorted_and_filtered_indices();
    assert_eq!(sorted_size, vec![2, 0, 1]);

    // 5. Sort by DateModified Descending (Alpha 300 -> Beta 200 -> Zeta 100)
    state.sort_field = EpubSortField::DateModified;
    state.sort_direction = SortDirection::Descending;
    let sorted_date = state.sorted_and_filtered_indices();
    assert_eq!(sorted_date, vec![1, 2, 0]);

    // 6. Sort by Status Ascending (Unconverted [1] -> ConvertedLocal [0] -> OnDevice [2])
    state.sort_field = EpubSortField::Status;
    state.sort_direction = SortDirection::Ascending;
    let sorted_status = state.sorted_and_filtered_indices();
    assert_eq!(sorted_status, vec![1, 0, 2]);

    // 7. Filter status + sort
    state.filter_status = Some("unconverted".into());
    let filtered = state.sorted_and_filtered_indices();
    assert_eq!(filtered, vec![1]);
}

#[test]
fn test_scan_progress_state_and_cancellation() {
    let sp = ScanProgressState::discovering();
    assert_eq!(sp.percentage(), 0);
    assert_eq!(sp.fraction(), 0.0);

    let sp_meta = ScanProgressState {
        phase: ScanPhase::ReadingMetadata {
            processed: 2,
            total: 4,
            current_file: "book.epub".into(),
        },
    };
    assert_eq!(sp_meta.percentage(), 50);
    assert!((sp_meta.fraction() - 0.5).abs() < 1e-5);

    let temp_dir = tempfile::tempdir().expect("Create temp dir");
    std::fs::write(temp_dir.path().join("A.epub"), b"dummy1").unwrap();
    std::fs::write(temp_dir.path().join("B.epub"), b"dummy2").unwrap();

    let dummy_dev = DeviceStatus {
        connected: false,
        model: "None".into(),
        used_gb: 0.0,
        total_gb: 0.0,
        path: None,
        root_path: None,
    };

    let progress = std::sync::Arc::new(std::sync::Mutex::new(ScanProgressState::discovering()));
    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let items = scan_local_epub_directory_with_progress(
        temp_dir.path(),
        true,
        &dummy_dev,
        Some(&progress),
        Some(&cancel),
    );
    assert_eq!(items.len(), 2);

    let final_phase = progress.lock().unwrap().phase.clone();
    assert!(matches!(
        final_phase,
        ScanPhase::ReadingMetadata { total: 2, .. }
    ));

    // Pre-cancelled scan returns empty immediately
    cancel.store(true, std::sync::atomic::Ordering::Release);
    let cancelled_items = scan_local_epub_directory_with_progress(
        temp_dir.path(),
        true,
        &dummy_dev,
        Some(&progress),
        Some(&cancel),
    );
    assert!(cancelled_items.is_empty());
}

#[test]
fn test_collect_device_kfx_stems_and_sanitized_title_matching() {
    let temp_dir = tempfile::tempdir().expect("Create temp dir");
    let epub_dir = temp_dir.path().join("epubs");
    let doc_dir = temp_dir.path().join("kindle_docs");
    std::fs::create_dir_all(&epub_dir).unwrap();
    std::fs::create_dir_all(&doc_dir).unwrap();

    // Device holds lowercase/sanitized KFX stems, plus a directory that happens to end with .kfx
    std::fs::write(doc_dir.join("Book_CON.kfx"), b"CONT").unwrap();
    std::fs::write(doc_dir.join("My_Great_Book.kfx"), b"CONT").unwrap();
    std::fs::create_dir_all(doc_dir.join("IgnoreDir.kfx")).unwrap();

    let stems = collect_device_kfx_stems(&doc_dir);
    assert!(stems.contains("book_con"));
    assert!(stems.contains("my_great_book"));
    assert!(!stems.contains("ignoredir"));

    // Local EPUB named "CON.epub" (no valid EPUB zip -> title falls back to stem "CON",
    // which sanitizes via KindleSync::sanitize_filename("CON") == "book_CON")
    std::fs::write(epub_dir.join("CON.epub"), b"not-a-zip").unwrap();
    std::fs::write(epub_dir.join("Unmatched.epub"), b"not-a-zip").unwrap();

    let dev = DeviceStatus {
        connected: true,
        model: "Kindle Paperwhite".into(),
        path: Some(doc_dir),
        root_path: Some(temp_dir.path().to_path_buf()),
        used_gb: 1.0,
        total_gb: 8.0,
    };

    let items = scan_local_epub_directory(&epub_dir, false, &dev);
    assert_eq!(items.len(), 2);

    let con_item = items.iter().find(|i| i.filename == "CON.epub").unwrap();
    assert_eq!(con_item.status, LocalEpubStatus::OnDevice);

    let unmatched = items
        .iter()
        .find(|i| i.filename == "Unmatched.epub")
        .unwrap();
    assert_eq!(unmatched.status, LocalEpubStatus::Unconverted);
}

#[test]
fn test_format_task_error_utf8_safe_and_context() {
    assert_eq!(format_task_error("Sync", "   \n  "), "Sync: Unknown error");
    assert_eq!(
        format_task_error("Conversion", "Conversion: already prefixed\nline2"),
        "Conversion: already prefixed line2"
    );

    let long_korean = "가나다라마바사".repeat(40); // multi-byte UTF-8 > 160 chars
    let formatted = format_task_error("Conversion", &long_korean);
    assert!(formatted.starts_with("Conversion: "));
    assert!(formatted.ends_with("..."));
    assert_eq!(formatted.chars().count(), 160);
}

#[test]
fn test_resolve_output_folder_target_validation() {
    let temp_dir = tempfile::tempdir().expect("Create temp dir");
    let sub_dir = temp_dir.path().join("-leading-dash-folder");
    std::fs::create_dir_all(&sub_dir).unwrap();
    let file_path = sub_dir.join("output.kfx");
    std::fs::write(&file_path, b"CONT").unwrap();

    let from_file = resolve_output_folder_target(&file_path).expect("Resolve from file");
    assert!(from_file.is_dir());
    assert!(!from_file.to_string_lossy().starts_with('-'));

    let from_dir = resolve_output_folder_target(&sub_dir).expect("Resolve from dir");
    assert_eq!(from_file, from_dir);

    let missing = temp_dir.path().join("does_not_exist");
    assert!(resolve_output_folder_target(&missing).is_err());
    assert!(resolve_output_folder_target(Path::new("")).is_err());
}

#[test]
fn test_apply_conversion_outcome_to_state_unified() {
    let book_a = PathBuf::from("/books/A.epub");
    let book_b = PathBuf::from("/books/B.epub");
    let mut tasks = vec![
        ConversionTask {
            id: 1,
            filename: "A.epub".into(),
            file_size_str: "10 KB".into(),
            status: TaskStatus::Converting,
            progress: 0.3,
            word_wise: true,
            origin: TaskOrigin::Batch(1),
        },
        ConversionTask {
            id: 2,
            filename: "B.epub".into(),
            file_size_str: "20 KB".into(),
            status: TaskStatus::Queued,
            progress: 0.0,
            word_wise: true,
            origin: TaskOrigin::Batch(1),
        },
    ];
    let mut items = vec![
        LocalEpubItem {
            id: 1,
            path: book_a.clone(),
            canonical_path: book_a.clone(),
            filename: "A.epub".into(),
            title: "Book A".into(),
            author: "Author A".into(),
            file_size_bytes: 10240,
            file_size_str: "10 KB".into(),
            modified_timestamp: 0,
            modified_str: "Just now".into(),
            is_selected: true,
            status: LocalEpubStatus::Processing {
                stage: "Packaging".into(),
                progress: 30,
            },
        },
        LocalEpubItem {
            id: 2,
            path: book_b.clone(),
            canonical_path: book_b.clone(),
            filename: "B.epub".into(),
            title: "Book B".into(),
            author: "Author B".into(),
            file_size_bytes: 20480,
            file_size_str: "20 KB".into(),
            modified_timestamp: 0,
            modified_str: "Just now".into(),
            is_selected: true,
            status: LocalEpubStatus::InQueue,
        },
    ];
    let mut bp = BatchProgressState {
        total_tasks: 2,
        completed_tasks: 0,
        failed_tasks: 0,
        active_tasks: 1,
        current_filename: "A.epub".into(),
        current_stage: "Packaging".into(),
        is_sync: true,
        is_cancelled: false,
    };
    let dev = DeviceStatus {
        connected: true,
        model: "Kindle".into(),
        path: Some(PathBuf::from("/kindle/documents")),
        root_path: Some(PathBuf::from("/kindle")),
        used_gb: 1.0,
        total_gb: 8.0,
    };
    let mut dev_files = Vec::new();
    let mut status_msg = None;

    // 1. Sync failure with Word Wise warning preserves local KFX status, clears selection, records failure
    apply_conversion_outcome_to_state(
        &mut tasks,
        &mut items,
        Some(&mut bp),
        &mut dev_files,
        &dev,
        &mut status_msg,
        1,
        &book_a,
        ConversionOutcome::Finished(ConversionResult {
            output_path: PathBuf::from("/books/A.kfx"),
            total_bytes: 4096,
            synced_to_device: false,
            synced_device_path: None,
            sync_error: Some("MTP write timeout".into()),
            word_wise_glosses: Some(0),
            word_wise_error: Some("KLL failed".into()),
            sdr_error: None,
            warnings: Vec::new(),
        }),
    );
    assert!(matches!(tasks[0].status, TaskStatus::SyncFailed(_)));
    assert_eq!(items[0].status, LocalEpubStatus::ConvertedLocal);
    assert!(!items[0].is_selected);
    assert_eq!(bp.failed_tasks, 1);
    assert_eq!(bp.completed_tasks, 0);
    assert!(
        status_msg
            .as_ref()
            .is_some_and(|(m, is_err)| *is_err && m.contains("Word Wise:"))
    );

    // 2. Cancelled outcome transitions queued task & item cleanly
    apply_conversion_outcome_to_state(
        &mut tasks,
        &mut items,
        Some(&mut bp),
        &mut dev_files,
        &dev,
        &mut status_msg,
        2,
        &book_b,
        ConversionOutcome::Cancelled,
    );
    assert!(matches!(tasks[1].status, TaskStatus::Failed(_)));
    assert_eq!(items[1].status, LocalEpubStatus::Unconverted);
    assert_eq!(bp.failed_tasks, 2);
    assert!((bp.overall_progress() - 1.0).abs() < 1e-5);
}

#[test]
fn test_contains_ascii_or_unicode_icase_parity_and_edge_cases() {
    // Empty needle always matches
    assert!(contains_ascii_or_unicode_icase("", ""));
    assert!(contains_ascii_or_unicode_icase("Dune", ""));

    // Empty or shorter haystack
    assert!(!contains_ascii_or_unicode_icase("", "dune"));
    assert!(!contains_ascii_or_unicode_icase("Du", "dune"));

    // ASCII fast path
    assert!(contains_ascii_or_unicode_icase(
        "The Way of Kings.epub",
        "way of kings"
    ));
    assert!(contains_ascii_or_unicode_icase("Brandon Sanderson", "sand"));
    assert!(!contains_ascii_or_unicode_icase(
        "Brandon Sanderson",
        "tolkien"
    ));

    // Unicode accented + multi-byte CJK/Korean + Turkish dotted I
    let pairs = [
        ("Café au Lait", "café", true),
        ("Café au Lait", "LAIT", true),
        ("Übermensch", "über", true),
        ("한글 EPUB 테스트", "epub", true),
        ("한글 EPUB 테스트", "테스트", true),
        ("한글 EPUB 테스트", "소설", false),
        ("İstanbul Chronicles", "i\u{307}stanbul", true),
        ("Kelvin Key", "key", true),
        ("Ελληνικά Βιβλία", "ελλην", true),
        ("Ελληνικά Βιβλία", "αθήνα", false),
    ];

    for (haystack, needle, expected) in pairs {
        let needle_lower = needle.to_lowercase();
        assert_eq!(
            contains_ascii_or_unicode_icase(haystack, &needle_lower),
            expected,
            "failed for haystack={haystack:?}, needle={needle:?}"
        );
        assert_eq!(
            contains_ascii_or_unicode_icase(haystack, &needle_lower),
            haystack.to_lowercase().contains(&needle_lower),
            "parity mismatch for haystack={haystack:?}, needle={needle:?}"
        );
    }
}

#[test]
fn test_compare_authors_unknown_last() {
    assert_eq!(
        compare_authors_unknown_last("Unknown", "Arthur"),
        std::cmp::Ordering::Greater
    );
    assert_eq!(
        compare_authors_unknown_last("Arthur", "unknown"),
        std::cmp::Ordering::Less
    );
    assert_eq!(
        compare_authors_unknown_last("Unknown", "unknown"),
        std::cmp::Ordering::Equal
    );
    assert_eq!(
        compare_authors_unknown_last("alice", "Bob"),
        std::cmp::Ordering::Less
    );
}

#[test]
fn test_build_conversion_options_wires_device_root() {
    let settings_on = ConversionSettings {
        content_type: "EBOK".into(),
        word_wise: true,
        auto_deploy: true,
    };
    let settings_off = ConversionSettings {
        auto_deploy: false,
        ..settings_on.clone()
    };

    // 1. Explicit root_path is wired directly when auto_deploy && connected
    let dev_with_root = DeviceStatus {
        connected: true,
        model: "Kindle".into(),
        path: Some(PathBuf::from("/mnt/kindle/documents")),
        root_path: Some(PathBuf::from("/mnt/kindle")),
        used_gb: 1.0,
        total_gb: 16.0,
    };
    let opts = build_conversion_options(&settings_on, &dev_with_root);
    assert!(opts.auto_deploy);
    assert_eq!(opts.device_root, Some(PathBuf::from("/mnt/kindle")));

    // 2. Missing root_path falls back to parent of device.path
    let dev_path_only = DeviceStatus {
        root_path: None,
        ..dev_with_root.clone()
    };
    let opts_fallback = build_conversion_options(&settings_on, &dev_path_only);
    assert!(opts_fallback.auto_deploy);
    assert_eq!(
        opts_fallback.device_root,
        Some(PathBuf::from("/mnt/kindle"))
    );

    // 3. auto_deploy == false clears both auto_deploy and device_root
    let opts_no_deploy = build_conversion_options(&settings_off, &dev_with_root);
    assert!(!opts_no_deploy.auto_deploy);
    assert!(opts_no_deploy.device_root.is_none());

    // 4. Disconnected device clears both auto_deploy and device_root
    let dev_disconnected = DeviceStatus {
        connected: false,
        ..dev_with_root
    };
    let opts_disconnected = build_conversion_options(&settings_on, &dev_disconnected);
    assert!(!opts_disconnected.auto_deploy);
    assert!(opts_disconnected.device_root.is_none());
}

#[test]
fn test_apply_conversion_outcome_uses_synced_device_path_total_bytes_and_sdr_error() {
    let epub_con = PathBuf::from("/books/CON.epub");
    let epub_sdr = PathBuf::from("/books/SdrWarn.epub");
    let mut tasks = vec![
        ConversionTask {
            id: 1,
            filename: "CON.epub".into(),
            file_size_str: "10 KB".into(),
            status: TaskStatus::Converting,
            progress: 0.5,
            word_wise: true,
            origin: TaskOrigin::Batch(1),
        },
        ConversionTask {
            id: 2,
            filename: "SdrWarn.epub".into(),
            file_size_str: "12 KB".into(),
            status: TaskStatus::Converting,
            progress: 0.5,
            word_wise: true,
            origin: TaskOrigin::Batch(1),
        },
    ];
    let mut items = vec![
        LocalEpubItem {
            id: 1,
            path: epub_con.clone(),
            canonical_path: epub_con.clone(),
            filename: "CON.epub".into(),
            title: "CON".into(),
            author: "Author".into(),
            file_size_bytes: 10240,
            file_size_str: "10 KB".into(),
            modified_timestamp: 0,
            modified_str: "Just now".into(),
            is_selected: true,
            status: LocalEpubStatus::Processing {
                stage: "Sync".into(),
                progress: 50,
            },
        },
        LocalEpubItem {
            id: 2,
            path: epub_sdr.clone(),
            canonical_path: epub_sdr.clone(),
            filename: "SdrWarn.epub".into(),
            title: "SdrWarn".into(),
            author: "Author".into(),
            file_size_bytes: 12288,
            file_size_str: "12 KB".into(),
            modified_timestamp: 0,
            modified_str: "Just now".into(),
            is_selected: true,
            status: LocalEpubStatus::Processing {
                stage: "Sync".into(),
                progress: 50,
            },
        },
    ];
    let dev = DeviceStatus {
        connected: true,
        model: "Kindle".into(),
        path: Some(PathBuf::from("/kindle/documents")),
        root_path: Some(PathBuf::from("/kindle")),
        used_gb: 1.0,
        total_gb: 8.0,
    };
    let mut dev_files = Vec::new();
    let mut status_msg = None;

    // 1. Sanitized synced_device_path and non-zero total_bytes are preserved
    let sanitized_dev_path = PathBuf::from("/kindle/documents/book_CON.kfx");
    apply_conversion_outcome_to_state(
        &mut tasks,
        &mut items,
        None,
        &mut dev_files,
        &dev,
        &mut status_msg,
        1,
        &epub_con,
        ConversionOutcome::Finished(ConversionResult {
            output_path: PathBuf::from("/books/CON.kfx"),
            total_bytes: 2048,
            synced_to_device: true,
            synced_device_path: Some(sanitized_dev_path.clone()),
            sync_error: None,
            word_wise_glosses: Some(25),
            word_wise_error: None,
            sdr_error: None,
            warnings: Vec::new(),
        }),
    );
    assert_eq!(dev_files.len(), 1);
    assert_eq!(dev_files[0].full_path, sanitized_dev_path);
    assert_eq!(dev_files[0].name, "book_CON.kfx");
    assert_eq!(dev_files[0].size_bytes, 2048);
    assert_eq!(dev_files[0].size_formatted, "2 KB");
    assert!(dev_files[0].has_word_wise);
    assert!(status_msg.is_none());

    // 2. sdr_error surfaces cleanly and suppresses has_word_wise while 0 bytes falls back to "Synced"
    apply_conversion_outcome_to_state(
        &mut tasks,
        &mut items,
        None,
        &mut dev_files,
        &dev,
        &mut status_msg,
        2,
        &epub_sdr,
        ConversionOutcome::Finished(ConversionResult {
            output_path: PathBuf::from("/books/SdrWarn.kfx"),
            total_bytes: 0,
            synced_to_device: true,
            synced_device_path: Some(PathBuf::from("/kindle/documents/SdrWarn.kfx")),
            sync_error: None,
            word_wise_glosses: Some(25),
            word_wise_error: None,
            sdr_error: Some("read-only volume".into()),
            warnings: Vec::new(),
        }),
    );
    assert_eq!(dev_files.len(), 2);
    assert_eq!(dev_files[1].size_bytes, 0);
    assert_eq!(dev_files[1].size_formatted, "Synced");
    assert!(!dev_files[1].has_word_wise);
    assert!(status_msg.as_ref().is_some_and(|(m, is_err)| *is_err
        && m.contains("Sidecar (.sdr):")
        && m.contains("read-only volume")));
}

#[test]
fn test_apply_conversion_outcome_updates_existing_device_file_in_place() {
    let epub_path = PathBuf::from("/books/Dune.epub");
    let dev_path = PathBuf::from("/kindle/documents/Dune.kfx");
    let mut tasks = vec![ConversionTask {
        id: 1,
        filename: "Dune.epub".into(),
        file_size_str: "1 MB".into(),
        status: TaskStatus::Syncing,
        progress: 0.9,
        word_wise: true,
        origin: TaskOrigin::Drop,
    }];
    let mut items = vec![LocalEpubItem {
        id: 1,
        path: epub_path.clone(),
        canonical_path: epub_path.clone(),
        filename: "Dune.epub".into(),
        title: "New Title".into(),
        author: "Frank Herbert".into(),
        file_size_bytes: 1_048_576,
        file_size_str: "1 MB".into(),
        modified_timestamp: 100,
        modified_str: "Just now".into(),
        is_selected: true,
        status: LocalEpubStatus::Processing {
            stage: "Sync".into(),
            progress: 90,
        },
    }];
    let dev = DeviceStatus {
        connected: true,
        model: "Kindle".into(),
        path: Some(PathBuf::from("/kindle/documents")),
        root_path: Some(PathBuf::from("/kindle")),
        used_gb: 1.0,
        total_gb: 8.0,
    };
    let mut dev_files = vec![KindleFile {
        name: "Dune.kfx".into(),
        title: "Old Title".into(),
        author: "Old Author".into(),
        format: "AZW3".into(),
        size_formatted: "512 B".into(),
        size_bytes: 512,
        modified: "2 days ago".into(),
        modified_timestamp: 12345,
        full_path: dev_path.clone(),
        has_word_wise: false,
        has_sdr: false,
    }];
    let mut status_msg = None;

    // 1. Folder-item re-sync updates all fields (including title & author) in place
    apply_conversion_outcome_to_state(
        &mut tasks,
        &mut items,
        None,
        &mut dev_files,
        &dev,
        &mut status_msg,
        1,
        &epub_path,
        ConversionOutcome::Finished(ConversionResult {
            output_path: PathBuf::from("/books/Dune.kfx"),
            total_bytes: 4096,
            synced_to_device: true,
            synced_device_path: Some(dev_path.clone()),
            sync_error: None,
            word_wise_glosses: Some(42),
            word_wise_error: None,
            sdr_error: None,
            warnings: Vec::new(),
        }),
    );
    assert_eq!(dev_files.len(), 1);
    assert_eq!(dev_files[0].full_path, dev_path);
    assert_eq!(dev_files[0].name, "Dune.kfx");
    assert_eq!(dev_files[0].format, "KFX");
    assert_eq!(dev_files[0].title, "New Title");
    assert_eq!(dev_files[0].author, "Frank Herbert");
    assert_eq!(dev_files[0].size_bytes, 4096);
    assert_eq!(dev_files[0].size_formatted, "4 KB");
    assert_eq!(dev_files[0].modified, "Just now");
    assert!(dev_files[0].modified_timestamp > 12345);
    assert!(dev_files[0].has_word_wise);
    assert!(dev_files[0].has_sdr);

    // 2. Drag-and-drop re-sync (folder_items empty) updates metrics/flags in place while preserving title & author
    let mut empty_items: Vec<LocalEpubItem> = Vec::new();
    apply_conversion_outcome_to_state(
        &mut tasks,
        &mut empty_items,
        None,
        &mut dev_files,
        &dev,
        &mut status_msg,
        1,
        &epub_path,
        ConversionOutcome::Finished(ConversionResult {
            output_path: PathBuf::from("/books/Dune.kfx"),
            total_bytes: 0,
            synced_to_device: true,
            synced_device_path: Some(dev_path.clone()),
            sync_error: None,
            word_wise_glosses: None,
            word_wise_error: None,
            sdr_error: None,
            warnings: Vec::new(),
        }),
    );
    assert_eq!(dev_files.len(), 1);
    assert_eq!(dev_files[0].title, "New Title");
    assert_eq!(dev_files[0].author, "Frank Herbert");
    assert_eq!(dev_files[0].size_bytes, 0);
    assert_eq!(dev_files[0].size_formatted, "Synced");
    assert_eq!(dev_files[0].modified, "Just now");
    assert!(!dev_files[0].has_word_wise);
    assert!(dev_files[0].has_sdr);
}

#[cfg(unix)]
#[test]
fn test_collect_epub_files_and_incoming_skip_symlinks() {
    use std::os::unix::fs::symlink;

    let temp = tempfile::tempdir().unwrap();
    let outside = temp.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("outside.epub"), b"outside").unwrap();
    std::fs::write(outside.join("outside_sub.epub"), b"outside_sub").unwrap();

    let scan_root = temp.path().join("scan_root");
    let sub_dir = scan_root.join("sub");
    std::fs::create_dir_all(&sub_dir).unwrap();

    let real_epub = scan_root.join("real.epub");
    let nested_epub = sub_dir.join("nested.epub");
    std::fs::write(&real_epub, vec![b'A'; 2048]).unwrap();
    std::fs::write(&nested_epub, vec![b'B'; 4096]).unwrap();

    symlink(
        outside.join("outside.epub"),
        scan_root.join("link_book.epub"),
    )
    .unwrap();
    symlink(&outside, scan_root.join("link_dir")).unwrap();

    let mut collected = Vec::new();
    collect_epub_files(&scan_root, true, 0, 5, &mut collected, None, None);
    collected.sort();
    let mut expected = vec![real_epub.clone(), nested_epub.clone()];
    expected.sort();
    assert_eq!(collected, expected);

    let incoming = collect_incoming_epub_paths(&scan_root);
    assert_eq!(incoming.len(), 2);
    assert_eq!(incoming[0].path, nested_epub);
    assert_eq!(
        incoming[0].canonical_path,
        canonicalize_path_fallback(&nested_epub)
    );
    assert_ne!(incoming[0].size_str, "Unknown");
    assert_eq!(incoming[1].path, real_epub);
    assert_eq!(
        incoming[1].canonical_path,
        canonicalize_path_fallback(&real_epub)
    );
    assert_ne!(incoming[1].size_str, "Unknown");

    assert!(collect_incoming_epub_paths(&scan_root.join("link_book.epub")).is_empty());
    assert!(collect_incoming_epub_paths(&scan_root.join("link_dir")).is_empty());
}

#[test]
fn test_strip_windows_extended_prefix_handles_unc_and_drive_paths() {
    assert_eq!(
        strip_windows_extended_prefix(PathBuf::from(r"\\?\C:\Users\Books")),
        PathBuf::from(r"C:\Users\Books")
    );
    assert_eq!(
        strip_windows_extended_prefix(PathBuf::from(r"\\?\UNC\server\share\Books")),
        PathBuf::from(r"\\server\share\Books")
    );
    assert_eq!(
        strip_windows_extended_prefix(PathBuf::from(r"C:\Users\Books")),
        PathBuf::from(r"C:\Users\Books")
    );
}

#[test]
fn test_apply_conversion_outcome_surfaces_warnings_with_error_precedence() {
    let mut tasks = vec![ConversionTask {
        id: 1,
        filename: "WarnBook.epub".into(),
        file_size_str: "10 KB".into(),
        status: TaskStatus::Converting,
        progress: 0.5,
        word_wise: true,
        origin: TaskOrigin::Drop,
    }];
    let mut items = Vec::new();
    let mut dev_files = Vec::new();
    let dev = DeviceStatus::default();
    let mut status_msg = None;

    apply_conversion_outcome_to_state(
        &mut tasks,
        &mut items,
        None,
        &mut dev_files,
        &dev,
        &mut status_msg,
        1,
        Path::new("/books/WarnBook.epub"),
        ConversionOutcome::Finished(ConversionResult {
            output_path: PathBuf::from("/books/WarnBook.kfx"),
            total_bytes: 1024,
            synced_to_device: false,
            synced_device_path: None,
            sync_error: None,
            word_wise_glosses: None,
            word_wise_error: None,
            sdr_error: None,
            warnings: vec![
                "Chapter 'c1.xhtml' is not valid UTF-8; decoded using Windows-1252 fallback."
                    .into(),
            ],
        }),
    );
    assert!(status_msg.as_ref().is_some_and(|(m, is_err)| !*is_err
        && m.contains("Warning:")
        && m.contains("Windows-1252")));

    let mut status_err_priority = None;
    apply_conversion_outcome_to_state(
        &mut tasks,
        &mut items,
        None,
        &mut dev_files,
        &dev,
        &mut status_err_priority,
        1,
        Path::new("/books/WarnBook.epub"),
        ConversionOutcome::Finished(ConversionResult {
            output_path: PathBuf::from("/books/WarnBook.kfx"),
            total_bytes: 1024,
            synced_to_device: false,
            synced_device_path: None,
            sync_error: Some("disk full".into()),
            word_wise_glosses: None,
            word_wise_error: None,
            sdr_error: None,
            warnings: vec!["non-fatal warning".into()],
        }),
    );
    assert!(
        status_err_priority
            .as_ref()
            .is_some_and(|(m, is_err)| *is_err && m.contains("Sync:"))
    );
}
