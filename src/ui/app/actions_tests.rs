use super::super::ExplorerFilterCounts;
use super::KindleStudio;
use crate::state::{
    ConversionOutcome, ConversionResult, ConversionSettings, ConversionTask, DeviceStatus,
    EpubSortField, KindleFile, LocalEpubItem, LocalEpubStatus, SortDirection, TaskOrigin,
    TaskStatus, canonicalize_path_fallback, collect_incoming_epub_paths,
};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

fn dummy_item(id: u64, path: PathBuf, selected: bool) -> LocalEpubItem {
    let canonical_path = canonicalize_path_fallback(&path);
    let filename = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    LocalEpubItem {
        id,
        path,
        canonical_path,
        filename: filename.clone(),
        title: filename,
        author: "Author".into(),
        file_size_bytes: 1024,
        file_size_str: "1 KB".into(),
        modified_timestamp: 0,
        modified_str: "Just now".into(),
        is_selected: selected,
        status: LocalEpubStatus::Unconverted,
    }
}

fn drop_item(path: PathBuf, size_opt: Option<String>) -> (PathBuf, PathBuf, Option<String>) {
    let canonical_path = canonicalize_path_fallback(&path);
    (path, canonical_path, size_opt)
}

#[test]
fn test_auto_deploy_not_mutated_and_monotonic_task_ids() {
    let mut studio = KindleStudio::new_for_test();
    studio.settings.auto_deploy = false;
    studio.device = DeviceStatus {
        connected: true,
        model: "Kindle".into(),
        path: Some(PathBuf::from("/tmp/docs")),
        root_path: Some(PathBuf::from("/tmp")),
        used_gb: 1.0,
        total_gb: 8.0,
    };
    let epub1 = PathBuf::from("/books/One.epub");
    let epub2 = PathBuf::from("/books/Two.epub");
    studio.folder_state.items = vec![
        dummy_item(1, epub1.clone(), true),
        dummy_item(2, epub2.clone(), false),
    ];

    let prep1 = studio
        .try_prepare_batch_run(true)
        .expect("Batch run should prepare");
    assert_eq!(prep1.num_workers, 1);
    assert!(prep1.run_settings.auto_deploy);
    assert!(
        !studio.settings.auto_deploy,
        "Batch sync run must NOT mutate self.settings.auto_deploy"
    );
    let id1 = studio.tasks[0].id;
    assert_eq!(id1, 1);

    // Simulate completion and clearing completed tasks, then run single convert with sync=false
    studio.apply_conversion_outcome(
        id1,
        &epub1,
        Some(prep1.run_generation),
        ConversionOutcome::Failed("mock".into()),
    );
    studio.batch_active_workers = 0;
    studio.batch_cancel_token = None;
    studio.batch_queue = None;
    studio.tasks.clear();

    studio.settings.auto_deploy = true;
    let (single_settings, canon2, _) = studio
        .try_prepare_single_convert(&epub2, None, false)
        .expect("Single convert should prepare");
    assert!(!single_settings.auto_deploy);
    assert!(
        studio.settings.auto_deploy,
        "Single convert(sync=false) must NOT mutate self.settings.auto_deploy"
    );

    let spawned = studio
        .enqueue_drop_jobs_state(vec![(epub2, canon2, None)], single_settings)
        .expect("Drop enqueue should succeed");
    assert_eq!(spawned, 1);
    let id2 = studio.tasks[0].id;
    assert!(
        id2 > id1,
        "next_task_id must stay strictly monotonic even after clearing tasks ({id2} > {id1})"
    );
}

#[test]
fn test_entry_guards_disconnected_empty_and_busy_eject() {
    let mut studio = KindleStudio::new_for_test();

    // 1. Disconnected device rejects sync batch, sync single, eject, and delete
    studio.folder_state.items = vec![dummy_item(1, PathBuf::from("/tmp/A.epub"), true)];
    assert!(studio.try_prepare_batch_run(true).is_err());
    assert!(
        studio
            .try_prepare_single_convert(Path::new("/tmp/A.epub"), None, true)
            .is_err()
    );
    assert!(studio.try_begin_eject().is_err());
    assert!(
        studio
            .try_begin_delete_file(Path::new("/tmp/A.kfx"))
            .is_err()
    );

    // 2. Empty selection rejected
    studio.folder_state.items[0].is_selected = false;
    assert!(studio.try_prepare_batch_run(false).is_err());

    // 3. Active task prevents eject_device
    studio.device = DeviceStatus {
        connected: true,
        model: "Kindle".into(),
        path: Some(PathBuf::from("/tmp")),
        root_path: Some(PathBuf::from("/tmp")),
        used_gb: 1.0,
        total_gb: 8.0,
    };
    studio.tasks.push(ConversionTask {
        id: 42,
        filename: "Active.epub".into(),
        file_size_str: "1 KB".into(),
        status: TaskStatus::Converting,
        progress: 0.5,
        word_wise: true,
        origin: TaskOrigin::Batch(1),
    });
    assert!(studio.try_begin_eject().is_err());

    // 4. Active eject prevents batch, single, drop enqueue, delete, and stale device refresh
    studio.tasks.clear();
    studio.eject_in_progress = true;
    studio.folder_state.items[0].is_selected = true;
    assert!(studio.try_prepare_batch_run(false).is_err());
    assert!(
        studio
            .try_prepare_single_convert(Path::new("/tmp/A.epub"), None, false)
            .is_err()
    );
    assert!(
        studio
            .enqueue_drop_jobs_state(
                vec![drop_item(PathBuf::from("/tmp/A.epub"), None)],
                ConversionSettings::default()
            )
            .is_err()
    );
    assert!(
        studio
            .try_begin_delete_file(Path::new("/tmp/A.kfx"))
            .is_err()
    );

    let stale_gen = studio.device_refresh_generation;
    assert!(!studio.apply_device_refresh_result(
        stale_gen,
        DeviceStatus {
            connected: true,
            model: "Kindle".into(),
            path: Some(PathBuf::from("/tmp")),
            root_path: Some(PathBuf::from("/tmp")),
            used_gb: 1.0,
            total_gb: 8.0,
        },
        Vec::new(),
        false
    ));
}

#[test]
fn test_delete_file_pathbuf_keyed_survives_concurrent_refresh() {
    let mut studio = KindleStudio::new_for_test();
    let author_a = PathBuf::from("/kindle/documents/AuthorA/Dune.kfx");
    let author_b = PathBuf::from("/kindle/documents/AuthorB/Dune.kfx");
    let make_file = |p: &PathBuf, author: &str| KindleFile {
        name: "Dune.kfx".into(),
        title: "Dune".into(),
        author: author.into(),
        format: "KFX".into(),
        size_formatted: "1 KB".into(),
        size_bytes: 100,
        modified: "Just now".into(),
        modified_timestamp: 0,
        full_path: p.clone(),
        has_word_wise: false,
        has_sdr: false,
    };

    studio.device = DeviceStatus {
        connected: true,
        model: "Kindle".into(),
        path: Some(PathBuf::from("/kindle/documents")),
        root_path: Some(PathBuf::from("/kindle")),
        used_gb: 1.0,
        total_gb: 8.0,
    };

    // Concurrent refresh removed AuthorA/Dune.kfx while AuthorB/Dune.kfx (same filename) remains
    studio.files = vec![make_file(&author_b, "AuthorB")];
    studio.confirm_delete_file = Some(author_a.clone());
    let res = studio.try_begin_delete_file(&author_a);
    assert!(res.is_err());
    assert!(studio.confirm_delete_file.is_none());
    assert_eq!(studio.files.len(), 1);
    assert_eq!(studio.files[0].full_path, author_b);

    // When both exist, targeting AuthorA/Dune.kfx resolves ONLY AuthorA/Dune.kfx
    studio.files = vec![
        make_file(&author_a, "AuthorA"),
        make_file(&author_b, "AuthorB"),
    ];
    studio.confirm_delete_file = Some(author_a.clone());
    let (target, _) = studio
        .try_begin_delete_file(&author_a)
        .expect("Exact PathBuf match should succeed");
    assert_eq!(target.full_path, author_a);
    assert!(studio.confirm_delete_file.is_none());
}

#[test]
fn test_batch_cancel_cleans_queued_tasks_and_prior_token() {
    let mut studio = KindleStudio::new_for_test();
    studio.folder_state.items = (1..=4)
        .map(|i| dummy_item(i, PathBuf::from(format!("/books/Book{i}.epub")), true))
        .collect();

    let prep1 = studio
        .try_prepare_batch_run(false)
        .expect("First batch prepares");
    assert_eq!(prep1.run_generation, 1);
    assert!(!prep1.cancel_token.load(Ordering::SeqCst));

    // Simulate active worker count finishing at cancel
    studio.batch_active_workers = 0;
    studio.cancel_batch_state();

    assert!(prep1.cancel_token.load(Ordering::SeqCst));
    assert!(studio.batch_cancel_token.is_none());
    assert!(studio.batch_queue.is_none());
    assert!(
        !studio
            .tasks
            .iter()
            .any(|t| t.status == TaskStatus::Queued || t.status == TaskStatus::Converting)
    );
    assert!(
        !studio
            .folder_state
            .items
            .iter()
            .any(|i| i.status == LocalEpubStatus::InQueue)
    );
    let bp = studio.folder_state.batch_progress.as_ref().unwrap();
    assert!(bp.is_cancelled);
    assert!((bp.overall_progress() - 1.0).abs() < 1e-5);

    // Starting a new batch while a prior cancelled token exists signals/replaces it cleanly
    let stale_token = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    studio.batch_cancel_token = Some(stale_token);
    studio.folder_state.batch_progress = None;
    for item in &mut studio.folder_state.items {
        item.is_selected = true;
    }
    let prep2 = studio
        .try_prepare_batch_run(false)
        .expect("New batch after cancelled token should start");
    assert_eq!(prep2.run_generation, 2);
    assert!(!prep2.cancel_token.load(Ordering::SeqCst));
}

#[test]
fn test_drop_pool_bounded_to_four_workers_and_incoming_dir_walk() {
    let tmp = tempfile::tempdir().expect("tempdir");
    for i in 1..=6 {
        std::fs::write(tmp.path().join(format!("Drop{i}.epub")), b"dummy").unwrap();
    }
    std::fs::write(tmp.path().join("Notes.txt"), b"txt").unwrap();

    let discovered = collect_incoming_epub_paths(tmp.path());
    assert_eq!(discovered.len(), 6);

    let mut studio = KindleStudio::new_for_test();
    let jobs = discovered
        .into_iter()
        .map(|entry| (entry.path, entry.canonical_path, Some(entry.size_str)))
        .collect();
    let to_spawn = studio
        .enqueue_drop_jobs_state(jobs, ConversionSettings::default())
        .expect("Should enqueue drop jobs");
    assert_eq!(
        to_spawn, 4,
        "Drop worker pool must cap at 4 concurrent workers"
    );
    assert_eq!(studio.drop_active_workers, 4);
    assert_eq!(studio.tasks.len(), 6);
}

#[test]
fn test_superseded_device_refresh_discarded() {
    let mut studio = KindleStudio::new_for_test();
    studio.device_refresh_generation = 2;

    let stale_applied = studio.apply_device_refresh_result(
        1,
        DeviceStatus {
            connected: true,
            model: "Old Kindle".into(),
            path: Some(PathBuf::from("/old")),
            root_path: Some(PathBuf::from("/old")),
            used_gb: 1.0,
            total_gb: 8.0,
        },
        Vec::new(),
        false,
    );
    assert!(!stale_applied);
    assert!(!studio.device.connected);

    let current_applied = studio.apply_device_refresh_result(
        2,
        DeviceStatus {
            connected: true,
            model: "Kindle Paperwhite".into(),
            path: Some(PathBuf::from("/new/documents")),
            root_path: Some(PathBuf::from("/new")),
            used_gb: 2.0,
            total_gb: 16.0,
        },
        Vec::new(),
        false,
    );
    assert!(current_applied);
    assert!(studio.device.connected);
    assert_eq!(studio.device.model, "Kindle Paperwhite");
}

#[test]
fn test_sort_column_transitions() {
    let mut field = EpubSortField::Title;
    let mut dir = SortDirection::Ascending;

    // Clicking active Title toggles Ascending -> Descending -> Ascending
    KindleStudio::apply_sort_column_transition(&mut field, &mut dir, EpubSortField::Title);
    assert_eq!(field, EpubSortField::Title);
    assert_eq!(dir, SortDirection::Descending);

    KindleStudio::apply_sort_column_transition(&mut field, &mut dir, EpubSortField::Title);
    assert_eq!(field, EpubSortField::Title);
    assert_eq!(dir, SortDirection::Ascending);

    // Clicking FileSize / DateModified starts Descending
    KindleStudio::apply_sort_column_transition(&mut field, &mut dir, EpubSortField::FileSize);
    assert_eq!(field, EpubSortField::FileSize);
    assert_eq!(dir, SortDirection::Descending);

    KindleStudio::apply_sort_column_transition(&mut field, &mut dir, EpubSortField::FileSize);
    assert_eq!(dir, SortDirection::Ascending);

    KindleStudio::apply_sort_column_transition(&mut field, &mut dir, EpubSortField::DateModified);
    assert_eq!(field, EpubSortField::DateModified);
    assert_eq!(dir, SortDirection::Descending);

    // Clicking Author / Status starts Ascending
    KindleStudio::apply_sort_column_transition(&mut field, &mut dir, EpubSortField::Author);
    assert_eq!(field, EpubSortField::Author);
    assert_eq!(dir, SortDirection::Ascending);

    KindleStudio::apply_sort_column_transition(&mut field, &mut dir, EpubSortField::Status);
    assert_eq!(field, EpubSortField::Status);
    assert_eq!(dir, SortDirection::Ascending);
}

#[test]
fn test_folder_view_cache_hit_and_invalidation() {
    let mut studio = KindleStudio::new_for_test();
    let path_a = PathBuf::from("/books/Zebra.epub");
    let path_b = PathBuf::from("/books/Alpha.epub");
    let mut item_a = dummy_item(1, path_a.clone(), true);
    item_a.title = "Zebra Tales".into();
    item_a.author = "Zane".into();
    item_a.file_size_bytes = 5_000;
    let mut item_b = dummy_item(2, path_b.clone(), false);
    item_b.title = "Alpha Café".into();
    item_b.author = "Alice".into();
    item_b.file_size_bytes = 1_000;

    studio.folder_state.items = vec![item_a, item_b];
    studio.mark_folder_items_dirty();
    assert_eq!(studio.folder_data_epoch, 1);

    // 1. Initial lookup computes [1, 0] (Alpha before Zebra), second lookup hits cache (same Arc pointer)
    let first = studio.cached_folder_indices();
    assert_eq!(&*first, &[1, 0]);
    let second = studio.cached_folder_indices();
    assert!(
        Arc::ptr_eq(&first, &second),
        "Unchanged folder view must return cached Arc pointer"
    );

    // 2. Sort column change invalidates cache
    KindleStudio::apply_sort_column_transition(
        &mut studio.folder_state.sort_field,
        &mut studio.folder_state.sort_direction,
        EpubSortField::FileSize,
    );
    let sorted_size = studio.cached_folder_indices();
    assert!(!Arc::ptr_eq(&first, &sorted_size));
    assert_eq!(&*sorted_size, &[0, 1]);

    // 3. Search query change (Unicode case-insensitive) invalidates cache
    studio.folder_state.search_query = "CAFÉ".into();
    let searched = studio.cached_folder_indices();
    assert!(!Arc::ptr_eq(&sorted_size, &searched));
    assert_eq!(&*searched, &[1]);

    // 4. Filter + item status mutation via apply_conversion_outcome bumps epoch and invalidates cache
    studio.folder_state.search_query.clear();
    studio.folder_state.filter_status = Some("converted".into());
    let before_convert = studio.cached_folder_indices();
    assert!(before_convert.is_empty());

    let epoch_before = studio.folder_data_epoch;
    studio.apply_conversion_outcome(
        99,
        &path_a,
        None,
        ConversionOutcome::Finished(ConversionResult {
            output_path: PathBuf::from("/books/Zebra.kfx"),
            total_bytes: 2048,
            synced_to_device: false,
            synced_device_path: None,
            sync_error: None,
            word_wise_glosses: None,
            word_wise_error: None,
            sdr_error: None,
            warnings: Vec::new(),
        }),
    );
    assert!(studio.folder_data_epoch > epoch_before);
    let after_convert = studio.cached_folder_indices();
    assert!(!Arc::ptr_eq(&before_convert, &after_convert));
    assert_eq!(&*after_convert, &[0]);

    // 5. Batch prepare & cancel also bump epoch on item status transitions
    studio.folder_state.filter_status = Some("in_queue".into());
    studio.folder_state.items[1].is_selected = true;
    studio.mark_folder_items_dirty();
    let prep = studio.try_prepare_batch_run(false).expect("prepare batch");
    assert_eq!(&*studio.cached_folder_indices(), &[1]);
    assert!(prep.run_generation > 0);
    studio.batch_active_workers = 0;
    studio.cancel_batch_state();
    assert!(studio.cached_folder_indices().is_empty());
}

#[test]
fn test_explorer_view_cache_hit_invalidation_and_counts() {
    let mut studio = KindleStudio::new_for_test();
    let make_file =
        |name: &str, title: &str, author: &str, format: &str, ww: bool, sz: u64| KindleFile {
            name: name.into(),
            title: title.into(),
            author: author.into(),
            format: format.into(),
            size_formatted: format!("{sz} B"),
            size_bytes: sz,
            modified: "Just now".into(),
            modified_timestamp: sz,
            full_path: PathBuf::from(format!("/kindle/documents/{name}")),
            has_word_wise: ww,
            has_sdr: true,
        };

    studio.device = DeviceStatus {
        connected: true,
        model: "Kindle".into(),
        path: Some(PathBuf::from("/kindle/documents")),
        root_path: Some(PathBuf::from("/kindle")),
        used_gb: 1.0,
        total_gb: 8.0,
    };
    studio.device_refresh_generation = 5;

    let files = vec![
        make_file("Zeta.kfx", "Zeta Story", "Unknown", "KFX", true, 500),
        make_file("Alpha.azw3", "Alpha Café", "Alice", "AZW3", false, 900),
        make_file("Beta.mobi", "Beta Book", "Bob", "MOBI", true, 200),
    ];
    assert!(studio.apply_device_refresh_result(5, studio.device.clone(), files, false));
    assert_eq!(studio.files_data_epoch, 1);

    // 1. Counts computed in single pass & cached Arc pointer reused on hit
    let (counts1, idx1) = studio.cached_explorer_view();
    assert_eq!(
        counts1,
        ExplorerFilterCounts {
            all: 3,
            kfx: 1,
            word_wise: 2,
            azw3: 1,
            mobi: 1,
        }
    );
    // Title Ascending: Alpha (1), Beta (2), Zeta (0)
    assert_eq!(&*idx1, &[1, 2, 0]);

    let (counts2, idx2) = studio.cached_explorer_view();
    assert_eq!(counts1, counts2);
    assert!(Arc::ptr_eq(&idx1, &idx2));

    // 2. Filter chip change invalidates cache while preserving accurate counts
    studio.filter_format = Some("WORDWISE".into());
    let (counts3, idx3) = studio.cached_explorer_view();
    assert_eq!(counts3, counts1);
    assert!(!Arc::ptr_eq(&idx1, &idx3));
    assert_eq!(&*idx3, &[2, 0]);

    // 3. Search query (Unicode case-insensitive) invalidates cache
    studio.filter_format = None;
    studio.search_query = "CAFÉ".into();
    let (_, idx4) = studio.cached_explorer_view();
    assert_eq!(&*idx4, &[1]);

    // 4. Sort column transition invalidates cache (Author ascending puts Unknown last)
    studio.search_query.clear();
    KindleStudio::apply_sort_column_transition(
        &mut studio.explorer_sort_field,
        &mut studio.explorer_sort_direction,
        EpubSortField::Author,
    );
    let (_, idx5) = studio.cached_explorer_view();
    assert_eq!(&*idx5, &[1, 2, 0]); // Alice, Bob, Unknown

    // 5. Synced conversion outcome updates self.files and bumps files_data_epoch
    let prev_epoch = studio.files_data_epoch;
    studio.apply_conversion_outcome(
        10,
        Path::new("/books/Gamma.epub"),
        None,
        ConversionOutcome::Finished(ConversionResult {
            output_path: PathBuf::from("/books/Gamma.kfx"),
            total_bytes: 3072,
            synced_to_device: true,
            synced_device_path: Some(PathBuf::from("/kindle/documents/Gamma.kfx")),
            sync_error: None,
            word_wise_glosses: Some(42),
            word_wise_error: None,
            sdr_error: None,
            warnings: Vec::new(),
        }),
    );
    assert!(studio.files_data_epoch > prev_epoch);
    let (counts6, idx6) = studio.cached_explorer_view();
    assert!(!Arc::ptr_eq(&idx5, &idx6));
    assert_eq!(
        counts6,
        ExplorerFilterCounts {
            all: 4,
            kfx: 2,
            word_wise: 3,
            azw3: 1,
            mobi: 1,
        }
    );
}

#[test]
fn test_is_batch_active_blocks_while_cancelled_workers_draining() {
    let mut studio = KindleStudio::new_for_test();
    studio.folder_state.items = vec![
        dummy_item(1, PathBuf::from("/books/One.epub"), true),
        dummy_item(2, PathBuf::from("/books/Two.epub"), true),
    ];

    let prep = studio
        .try_prepare_batch_run(false)
        .expect("Batch should prepare");
    assert_eq!(prep.num_workers, 2);
    assert_eq!(studio.batch_active_workers, 2);
    assert!(studio.is_batch_active());

    // Cancel while workers are still draining: is_batch_active() must stay true
    studio.cancel_batch_state();
    assert!(studio.is_batch_active());
    for item in &mut studio.folder_state.items {
        item.is_selected = true;
    }
    assert!(
        studio.try_prepare_batch_run(false).is_err(),
        "Must reject new batch while cancelled workers are still draining"
    );
    assert!(
        studio
            .try_prepare_single_convert(Path::new("/books/One.epub"), None, false)
            .is_err(),
        "Must reject single convert while cancelled batch workers are still draining"
    );

    // Once draining workers finish, batch becomes inactive and a new batch can start
    studio.batch_active_workers = 0;
    studio.batch_cancel_token = None;
    studio.batch_queue = None;
    assert!(!studio.is_batch_active());
    assert!(studio.try_prepare_batch_run(false).is_ok());
}

#[test]
fn test_drop_worker_scheduling_incremental_global_cap_and_wakeup() {
    let mut studio = KindleStudio::new_for_test();
    studio.folder_state.items = vec![dummy_item(1, PathBuf::from("/books/Batch.epub"), true)];

    // 1. 1 active drop worker + 1 newly dropped book spawns 1 additional worker (not throttled to 0)
    let first_spawn = studio
        .enqueue_drop_jobs_state(
            vec![drop_item(
                PathBuf::from("/books/Drop1.epub"),
                Some("1 KB".into()),
            )],
            ConversionSettings::default(),
        )
        .expect("Enqueue first drop job");
    assert_eq!(first_spawn, 1);
    assert_eq!(studio.drop_active_workers, 1);

    // Simulate active worker popping Drop1 so queue is empty while 1 worker is busy
    let popped = studio.drop_queue.lock().unwrap().pop_front();
    assert!(popped.is_some());

    let second_spawn = studio
        .enqueue_drop_jobs_state(
            vec![drop_item(
                PathBuf::from("/books/Drop2.epub"),
                Some("1 KB".into()),
            )],
            ConversionSettings::default(),
        )
        .expect("Enqueue second drop job");
    assert_eq!(
        second_spawn, 1,
        "1 busy drop worker + 1 queued job must spawn 1 additional worker"
    );
    assert_eq!(studio.drop_active_workers, 2);

    // 2. Starting a batch while drop conversions are active is rejected
    assert!(
        studio.try_prepare_batch_run(false).is_err(),
        "Batch run must be rejected while drop workers/jobs are active"
    );

    // 3. Batch + drop obeys global MAX_TOTAL_CONVERSION_WORKERS (4)
    studio.drop_queue.lock().unwrap().clear();
    studio.drop_active_workers = 0;
    studio.batch_active_workers = 2;
    let under_batch_spawn = studio
        .enqueue_drop_jobs_state(
            vec![
                drop_item(PathBuf::from("/books/D1.epub"), Some("1 KB".into())),
                drop_item(PathBuf::from("/books/D2.epub"), Some("1 KB".into())),
                drop_item(PathBuf::from("/books/D3.epub"), Some("1 KB".into())),
            ],
            ConversionSettings::default(),
        )
        .expect("Enqueue drop jobs while batch active");
    assert_eq!(under_batch_spawn, 2);
    assert_eq!(
        studio.batch_active_workers + studio.drop_active_workers,
        4,
        "Combined batch + drop active workers must never exceed 4"
    );

    // Additional drop job while saturated spawns 0 workers but still queues task
    let tasks_before = studio.tasks.len();
    let saturated_spawn = studio
        .enqueue_drop_jobs_state(
            vec![drop_item(
                PathBuf::from("/books/D4.epub"),
                Some("1 KB".into()),
            )],
            ConversionSettings::default(),
        )
        .expect("Enqueue while saturated");
    assert_eq!(saturated_spawn, 0);
    assert_eq!(studio.tasks.len(), tasks_before + 1);

    // 4. Batch worker exit frees budget and wakes queued drop worker
    studio.batch_active_workers = 1;
    let woken_on_batch_exit = studio.claim_pending_drop_workers_state();
    assert_eq!(woken_on_batch_exit, 1);
    assert_eq!(studio.drop_active_workers, 3);
    assert_eq!(studio.batch_active_workers + studio.drop_active_workers, 4);

    // 5. Drop worker exit with remaining queued item wakes a replacement worker (zero stranding)
    studio.batch_active_workers = 0;
    studio.drop_active_workers = 0;
    let woken_on_drop_exit = studio.claim_pending_drop_workers_state();
    assert_eq!(woken_on_drop_exit, 4);
    assert_eq!(studio.drop_active_workers, 4);
}

#[test]
fn test_batch_cancel_preserves_completed_inflight_outcome() {
    use super::resolve_batch_worker_outcome;

    let make_res = || ConversionResult {
        output_path: PathBuf::from("/books/Finished.kfx"),
        total_bytes: 8192,
        synced_to_device: true,
        synced_device_path: Some(PathBuf::from("/kindle/documents/Finished.kfx")),
        sync_error: None,
        word_wise_glosses: Some(12),
        word_wise_error: None,
        sdr_error: None,
        warnings: Vec::new(),
    };

    // 1. Worker already finished with Ok(r) when cancel token became true -> preserve Finished(r)
    let outcome_ok_after_cancel = resolve_batch_worker_outcome(true, Ok(make_res()));
    assert!(matches!(
        outcome_ok_after_cancel,
        ConversionOutcome::Finished(_)
    ));

    // 2. Worker failed while cancelled -> Cancelled
    let outcome_err_after_cancel =
        resolve_batch_worker_outcome(true, Err("aborted mid-flight".into()));
    assert!(matches!(
        outcome_err_after_cancel,
        ConversionOutcome::Cancelled
    ));

    // 3. Worker failed without cancel -> Failed(msg)
    let outcome_err_normal = resolve_batch_worker_outcome(false, Err("corrupt epub".into()));
    assert!(matches!(
        outcome_err_normal,
        ConversionOutcome::Failed(ref msg) if msg == "corrupt epub"
    ));

    // 4. Applying Finished(r) after cancel still marks task Completed, item OnDevice, and adds to studio.files
    let mut studio = KindleStudio::new_for_test();
    let epub_path = PathBuf::from("/books/Finished.epub");
    studio.device = DeviceStatus {
        connected: true,
        model: "Kindle".into(),
        path: Some(PathBuf::from("/kindle/documents")),
        root_path: Some(PathBuf::from("/kindle")),
        used_gb: 1.0,
        total_gb: 8.0,
    };
    studio.folder_state.items = vec![dummy_item(1, epub_path.clone(), true)];
    let prep = studio
        .try_prepare_batch_run(true)
        .expect("Batch should prepare");
    let task_id = studio.tasks[0].id;
    // Simulate worker already in-flight (Converting / Processing) when user clicks Cancel
    studio.tasks[0].status = TaskStatus::Converting;
    studio.folder_state.items[0].status = LocalEpubStatus::Processing {
        stage: "Packaging & Sync".into(),
        progress: 80,
    };
    studio.cancel_batch_state();
    assert!(prep.cancel_token.load(Ordering::SeqCst));

    studio.apply_conversion_outcome(
        task_id,
        &epub_path,
        Some(prep.run_generation),
        outcome_ok_after_cancel,
    );
    assert_eq!(studio.tasks[0].status, TaskStatus::Completed);
    assert_eq!(
        studio.folder_state.items[0].status,
        LocalEpubStatus::OnDevice
    );
    assert_eq!(studio.files.len(), 1);
    assert_eq!(studio.files[0].name, "Finished.kfx");
}

#[test]
fn test_rescan_folder_guard_blocks_during_active_batch_and_processing() {
    let mut studio = KindleStudio::new_for_test();
    let book_a = PathBuf::from("/books/A.epub");
    let book_b = PathBuf::from("/books/B.epub");
    studio.folder_state.items = vec![dummy_item(1, book_a.clone(), true)];

    // 1. Idle state allows rescan
    assert!(studio.can_start_folder_rescan().is_ok());

    // 2. Active batch blocks rescan
    let _prep = studio
        .try_prepare_batch_run(false)
        .expect("Batch should prepare");
    assert!(studio.can_start_folder_rescan().is_err());

    // 3. In-flight folder scan completing while conversion is active must NOT clobber items
    studio.folder_state.scan_generation = 7;
    studio.folder_state.is_scanning = true;
    studio.folder_state.scan_progress = Some(crate::state::ScanProgressState::discovering());
    let applied_during_batch =
        studio.apply_folder_scan_result(7, vec![dummy_item(99, book_b.clone(), false)]);
    assert!(!applied_during_batch);
    assert!(!studio.folder_state.is_scanning);
    assert!(studio.folder_state.scan_progress.is_none());
    assert_eq!(studio.folder_state.items.len(), 1);
    assert_eq!(studio.folder_state.items[0].path, book_a);

    // 4. Clear batch, leave single item Processing -> still blocks rescan & completion overwrite
    studio.batch_active_workers = 0;
    studio.batch_cancel_token = None;
    studio.batch_queue = None;
    studio.folder_state.batch_progress = None;
    studio.folder_state.items[0].status = LocalEpubStatus::Processing {
        stage: "Packaging KFX".into(),
        progress: 40,
    };
    assert!(studio.can_start_folder_rescan().is_err());
    assert!(!studio.apply_folder_scan_result(7, vec![dummy_item(99, book_b.clone(), false)]));
    assert_eq!(studio.folder_state.items[0].path, book_a);

    // 5. Stale generation does not overwrite items or clear newer scan state
    studio.folder_state.items[0].status = LocalEpubStatus::Unconverted;
    studio.folder_state.scan_generation = 8;
    studio.folder_state.is_scanning = true;
    assert!(!studio.apply_folder_scan_result(7, vec![dummy_item(99, book_b.clone(), false)]));
    assert!(studio.folder_state.is_scanning);
    assert_eq!(studio.folder_state.items[0].path, book_a);

    // 6. Idle + matching generation applies scan result cleanly
    assert!(studio.can_start_folder_rescan().is_ok());
    assert!(studio.apply_folder_scan_result(8, vec![dummy_item(99, book_b.clone(), false)]));
    assert!(!studio.folder_state.is_scanning);
    assert_eq!(studio.folder_state.items.len(), 1);
    assert_eq!(studio.folder_state.items[0].path, book_b);
}

#[test]
fn test_tab_switch_coalescing_and_cooldown() {
    use super::TAB_REFRESH_COOLDOWN;
    use crate::state::StudioTab;
    use std::time::{Duration, Instant};

    let mut studio = KindleStudio::new_for_test();
    let t0 = Instant::now();

    // 1. Clicking the already-active tab (DualPane) is a no-op
    assert!(!studio.decide_tab_switch_refresh(StudioTab::DualPane, t0));
    assert_eq!(studio.tab, StudioTab::DualPane);

    // 2. Switching to a different tab when idle with no prior refresh triggers refresh
    assert!(studio.decide_tab_switch_refresh(StudioTab::Explorer, t0));
    assert_eq!(studio.tab, StudioTab::Explorer);

    // 3. In-flight refresh suppresses duplicate refresh while still switching tab
    studio.device_refresh_in_flight = true;
    assert!(!studio.decide_tab_switch_refresh(StudioTab::Convert, t0));
    assert_eq!(studio.tab, StudioTab::Convert);

    // Stale refresh generation must NOT clear in-flight flag for a newer refresh
    studio.device_refresh_generation = 3;
    assert!(!studio.apply_device_refresh_result(2, DeviceStatus::default(), Vec::new(), false));
    assert!(studio.device_refresh_in_flight);
    assert!(studio.last_device_refresh_at.is_none());

    // Matching generation clears in-flight and stamps last_device_refresh_at
    assert!(studio.apply_device_refresh_result(3, DeviceStatus::default(), Vec::new(), false));
    assert!(!studio.device_refresh_in_flight);
    assert!(studio.last_device_refresh_at.is_some());

    // 4. Within cooldown window -> switches tab without triggering refresh
    let stamped = studio.last_device_refresh_at.unwrap();
    let within_cooldown = stamped + TAB_REFRESH_COOLDOWN.saturating_sub(Duration::from_millis(1));
    assert!(!studio.decide_tab_switch_refresh(StudioTab::LocalFolder, within_cooldown));
    assert_eq!(studio.tab, StudioTab::LocalFolder);

    // 5. Past cooldown, eject_in_progress or active tasks still suppress refresh
    let after_cooldown = stamped + TAB_REFRESH_COOLDOWN;
    studio.eject_in_progress = true;
    assert!(!studio.decide_tab_switch_refresh(StudioTab::DualPane, after_cooldown));
    assert_eq!(studio.tab, StudioTab::DualPane);
    studio.eject_in_progress = false;

    studio.tasks.push(ConversionTask {
        id: 77,
        filename: "Busy.epub".into(),
        file_size_str: "2 KB".into(),
        status: TaskStatus::Converting,
        progress: 0.4,
        word_wise: false,
        origin: TaskOrigin::Drop,
    });
    assert!(!studio.decide_tab_switch_refresh(StudioTab::Explorer, after_cooldown));
    assert_eq!(studio.tab, StudioTab::Explorer);
    studio.tasks.clear();

    // 6. Past cooldown and completely idle -> triggers refresh
    assert!(studio.decide_tab_switch_refresh(StudioTab::Convert, after_cooldown));
    assert_eq!(studio.tab, StudioTab::Convert);
}

#[test]
fn test_drop_worker_auto_detect_triggers_device_file_refresh() {
    let mut studio = KindleStudio::new_for_test();
    studio.device_refresh_generation = 4;

    let connected_kindle = DeviceStatus {
        connected: true,
        model: "Kindle Paperwhite".into(),
        path: Some(PathBuf::from("/kindle/documents")),
        root_path: Some(PathBuf::from("/kindle")),
        used_gb: 2.0,
        total_gb: 16.0,
    };

    // 1. Fresh disconnected -> connected transition with matching generation returns true
    assert!(studio.should_apply_drop_detected_device(&connected_kindle, 4));

    // 2. Disconnected detected status returns false
    assert!(!studio.should_apply_drop_detected_device(&DeviceStatus::default(), 4));

    // 3. Stale generation (e.g. device refresh or eject ran concurrently) returns false
    assert!(!studio.should_apply_drop_detected_device(&connected_kindle, 3));

    // 4. Eject in progress returns false
    studio.eject_in_progress = true;
    assert!(!studio.should_apply_drop_detected_device(&connected_kindle, 4));
    studio.eject_in_progress = false;

    // 5. Already connected studio does not redundantly trigger transition
    studio.device = connected_kindle.clone();
    assert!(!studio.should_apply_drop_detected_device(&connected_kindle, 4));
}

#[test]
fn test_build_file_manager_command_validation_and_argv() {
    use super::{build_file_manager_command, spawn_file_manager};
    use std::ffi::OsStr;

    // Reject empty, flag-prefixed, NUL-containing, URI-like, and relative paths directly
    assert!(build_file_manager_command(Path::new("")).is_err());
    assert!(build_file_manager_command(Path::new("-rf")).is_err());
    assert!(build_file_manager_command(Path::new("--help")).is_err());
    assert!(build_file_manager_command(Path::new("/tmp/a\0b")).is_err());
    assert!(build_file_manager_command(Path::new("relative/dir")).is_err());
    assert!(build_file_manager_command(Path::new("https://example.com")).is_err());

    // Verify platform binary and argv slice for a valid absolute directory path
    #[cfg(windows)]
    let valid_dir = Path::new(r"C:\kfx_books_output");
    #[cfg(not(windows))]
    let valid_dir = Path::new("/tmp/kfx_books_output");
    let cmd = build_file_manager_command(valid_dir).expect("Valid directory should build cmd");
    let args: Vec<&OsStr> = cmd.get_args().collect();

    #[cfg(target_os = "macos")]
    {
        assert_eq!(cmd.get_program(), OsStr::new("open"));
        assert_eq!(args, vec![OsStr::new("--"), valid_dir.as_os_str()]);
    }
    #[cfg(target_os = "windows")]
    {
        assert_eq!(cmd.get_program(), OsStr::new("explorer"));
        assert_eq!(args, vec![valid_dir.as_os_str()]);
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        assert_eq!(cmd.get_program(), OsStr::new("xdg-open"));
        assert_eq!(args, vec![valid_dir.as_os_str()]);
    }

    // Verify spawn_file_manager rejects non-existent, relative, and symlinked paths without spawning
    let tmp = tempfile::tempdir().expect("tempdir");
    let missing = tmp.path().join("nonexistent_output_dir");
    let err = spawn_file_manager(&missing).expect_err("Non-existent path must be rejected");
    assert!(err.contains("non-directory"));
    assert!(spawn_file_manager(Path::new("relative/dir")).is_err());

    #[cfg(unix)]
    {
        let real_dir = tmp.path().join("real_dir");
        std::fs::create_dir(&real_dir).unwrap();
        let link_dir = tmp.path().join("link_dir");
        std::os::unix::fs::symlink(&real_dir, &link_dir).unwrap();
        let sym_err =
            spawn_file_manager(&link_dir).expect_err("Symlink directory must be rejected");
        assert!(sym_err.contains("symlink"));
    }
}

#[test]
fn test_shared_conversion_progress_coalescing_and_transitions() {
    use super::{ConversionProgressUpdate, ProgressDoneGuard, SharedConversionProgress};
    use crate::state::BatchProgressState;

    // 1. SharedConversionProgress coalescing, dirty-bit reset, clamping, NaN handling & guard
    let shared = SharedConversionProgress::new();
    assert!(!shared.is_done());
    assert_eq!(shared.take_if_dirty(), None);

    shared.record(f32::NAN, "NaN stage");
    assert_eq!(
        shared.take_if_dirty(),
        Some(ConversionProgressUpdate {
            progress: 0.0,
            stage: "NaN stage".into(),
        })
    );
    assert_eq!(shared.take_if_dirty(), None);

    // Multiple records coalesce to latest; out-of-range values clamp to [0.0, 1.0]
    shared.record(-0.25, "Too low");
    shared.record(1.75, "Clamped high");
    assert_eq!(
        shared.take_if_dirty(),
        Some(ConversionProgressUpdate {
            progress: 1.0,
            stage: "Clamped high".into(),
        })
    );
    assert_eq!(shared.take_if_dirty(), None);

    {
        let _guard = ProgressDoneGuard(shared.clone());
        assert!(!shared.is_done());
    }
    assert!(shared.is_done());

    // 2. KindleStudio::apply_conversion_progress synced workflow
    let mut studio = KindleStudio::new_for_test();
    let synced_path = PathBuf::from("/books/Synced.epub");
    let mut synced_item = dummy_item(1, synced_path.clone(), true);
    synced_item.status = LocalEpubStatus::InQueue;
    studio.folder_state.items = vec![synced_item];
    studio.batch_generation = 4;
    studio.folder_state.batch_progress = Some(BatchProgressState {
        total_tasks: 1,
        completed_tasks: 0,
        failed_tasks: 0,
        active_tasks: 1,
        current_filename: "Synced.epub".into(),
        current_stage: "Starting...".into(),
        is_sync: true,
        is_cancelled: false,
    });
    studio.push_task_bounded(ConversionTask {
        id: 101,
        filename: "Synced.epub".into(),
        file_size_str: "1 KB".into(),
        status: TaskStatus::Queued,
        progress: 0.0,
        word_wise: true,
        origin: TaskOrigin::Batch(4),
    });

    let epoch0 = studio.folder_data_epoch;
    assert!(studio.apply_conversion_progress(
        101,
        &synced_path,
        Some(4),
        0.10,
        "Reading and validating EPUB archive...",
    ));
    assert_eq!(studio.tasks[0].status, TaskStatus::Converting);
    assert!((studio.tasks[0].progress - 0.10).abs() < 1e-6);
    assert_eq!(
        studio.folder_state.items[0].status,
        LocalEpubStatus::Processing {
            stage: "Reading EPUB".into(),
            progress: 10,
        }
    );
    assert!(studio.folder_data_epoch > epoch0);
    assert_eq!(
        studio
            .folder_state
            .batch_progress
            .as_ref()
            .unwrap()
            .current_stage,
        "Reading EPUB"
    );

    // Advance to Word Wise (0.75)
    assert!(studio.apply_conversion_progress(
        101,
        &synced_path,
        Some(4),
        0.75,
        "Generating Word Wise lemma sidecar database...",
    ));
    assert_eq!(studio.tasks[0].status, TaskStatus::Converting);
    assert!((studio.tasks[0].progress - 0.75).abs() < 1e-6);
    assert_eq!(
        studio.folder_state.items[0].status,
        LocalEpubStatus::Processing {
            stage: "Word Wise".into(),
            progress: 75,
        }
    );

    // Monotonic guard: lower percentage (0.30) must NOT regress task or folder item progress
    assert!(studio.apply_conversion_progress(
        101,
        &synced_path,
        Some(3), // stale batch_generation must NOT overwrite batch_progress.current_stage
        0.30,
        "Serializing Yellowjacket KFX container...",
    ));
    assert!((studio.tasks[0].progress - 0.75).abs() < 1e-6);
    assert_eq!(
        studio.folder_state.items[0].status,
        LocalEpubStatus::Processing {
            stage: "Packaging KFX".into(),
            progress: 75,
        }
    );
    assert_eq!(
        studio
            .folder_state
            .batch_progress
            .as_ref()
            .unwrap()
            .current_stage,
        "Word Wise"
    );

    // Transition Converting -> Syncing at 0.90
    assert!(studio.apply_conversion_progress(
        101,
        &synced_path,
        Some(4),
        0.90,
        "Synchronizing to Kindle storage...",
    ));
    assert_eq!(studio.tasks[0].status, TaskStatus::Syncing);
    assert!((studio.tasks[0].progress - 0.90).abs() < 1e-6);
    assert_eq!(
        studio.folder_state.items[0].status,
        LocalEpubStatus::Processing {
            stage: "Syncing to Kindle".into(),
            progress: 90,
        }
    );
    assert_eq!(
        studio
            .folder_state
            .batch_progress
            .as_ref()
            .unwrap()
            .current_stage,
        "Syncing to Kindle"
    );

    // Terminal-state guard: once Completed & OnDevice, late progress callback is ignored
    studio.tasks[0].status = TaskStatus::Completed;
    studio.tasks[0].progress = 1.0;
    studio.folder_state.items[0].status = LocalEpubStatus::OnDevice;
    assert!(!studio.apply_conversion_progress(
        101,
        &synced_path,
        None,
        0.60,
        "Normalizing baseline cover image...",
    ));
    assert_eq!(studio.tasks[0].status, TaskStatus::Completed);
    assert!((studio.tasks[0].progress - 1.0).abs() < 1e-6);
    assert_eq!(
        studio.folder_state.items[0].status,
        LocalEpubStatus::OnDevice
    );

    // 3. Local-only conversion: 1.0 ("Conversion completed successfully.") must NOT falsely
    //    transition Converting -> Syncing
    let local_path = PathBuf::from("/books/LocalOnly.epub");
    let mut local_item = dummy_item(2, local_path.clone(), false);
    local_item.status = LocalEpubStatus::Processing {
        stage: "Starting...".into(),
        progress: 5,
    };
    studio.folder_state.items.push(local_item);
    studio.push_task_bounded(ConversionTask {
        id: 102,
        filename: "LocalOnly.epub".into(),
        file_size_str: "2 KB".into(),
        status: TaskStatus::Converting,
        progress: 0.75,
        word_wise: false,
        origin: TaskOrigin::Drop,
    });

    assert!(studio.apply_conversion_progress(
        102,
        &local_path,
        None,
        1.0,
        "Conversion completed successfully.",
    ));
    let local_task = studio.tasks.iter().find(|t| t.id == 102).unwrap();
    assert_eq!(
        local_task.status,
        TaskStatus::Converting,
        "Local-only 1.0 completion message must not falsely enter TaskStatus::Syncing"
    );
    assert!((local_task.progress - 1.0).abs() < 1e-6);
    let local_folder_item = studio
        .folder_state
        .items
        .iter()
        .find(|i| i.path == local_path)
        .unwrap();
    assert_eq!(
        local_folder_item.status,
        LocalEpubStatus::Processing {
            stage: "Conversion completed successfully.".into(),
            progress: 100,
        }
    );
}

#[test]
fn test_should_continue_scan_poll_cancels_on_entity_drop_or_stale_generation() {
    use super::should_continue_scan_poll;
    use std::sync::atomic::AtomicBool;

    // 1. Both update_ok and generation_matches true -> continue without cancelling
    let cancel_ok = AtomicBool::new(false);
    assert!(should_continue_scan_poll(true, true, &cancel_ok));
    assert!(!cancel_ok.load(Ordering::Acquire));

    // 2. Entity dropped (update_ok == false) -> cancel_token set to true & stop polling
    let cancel_dropped = AtomicBool::new(false);
    assert!(!should_continue_scan_poll(false, true, &cancel_dropped));
    assert!(cancel_dropped.load(Ordering::Acquire));

    // 3. Stale scan generation (generation_matches == false) -> cancel_token set to true & stop
    let cancel_stale = AtomicBool::new(false);
    assert!(!should_continue_scan_poll(true, false, &cancel_stale));
    assert!(cancel_stale.load(Ordering::Acquire));

    // 4. Both false -> cancel_token set to true & stop
    let cancel_both = AtomicBool::new(false);
    assert!(!should_continue_scan_poll(false, false, &cancel_both));
    assert!(cancel_both.load(Ordering::Acquire));
}

#[test]
fn test_bounded_task_history_preserves_active_and_caps_completed_at_200() {
    use super::MAX_TASK_HISTORY;

    let mut studio = KindleStudio::new_for_test();

    // Insert 250 completed/failed historical tasks (IDs 1..=250; newest prepended at index 0)
    for id in 1u64..=250 {
        let status = match id % 4 {
            0 => TaskStatus::Completed,
            1 => TaskStatus::ConvertedLocalOnly,
            2 => TaskStatus::Failed("err".into()),
            _ => TaskStatus::SyncFailed("sync err".into()),
        };
        studio.push_task_bounded(ConversionTask {
            id,
            filename: format!("Hist{id}.epub"),
            file_size_str: "1 KB".into(),
            status,
            progress: 1.0,
            word_wise: false,
            origin: TaskOrigin::Drop,
        });
    }

    // Insert 5 active tasks across Queued / Converting / Syncing (IDs 1001..=1005)
    let active_specs = [
        (1001u64, TaskStatus::Queued, 0.0),
        (1002u64, TaskStatus::Converting, 0.3),
        (1003u64, TaskStatus::Syncing, 0.9),
        (1004u64, TaskStatus::Queued, 0.0),
        (1005u64, TaskStatus::Converting, 0.6),
    ];
    for (id, status, progress) in active_specs {
        studio.push_task_bounded(ConversionTask {
            id,
            filename: format!("Active{id}.epub"),
            file_size_str: "2 KB".into(),
            status,
            progress,
            word_wise: true,
            origin: TaskOrigin::Drop,
        });
    }

    assert_eq!(studio.tasks.len(), MAX_TASK_HISTORY + 5);

    // All 5 active tasks preserved
    for active_id in 1001u64..=1005 {
        assert!(
            studio.tasks.iter().any(|t| t.id == active_id),
            "Active task {active_id} must be preserved"
        );
    }

    // Newest 200 completed/failed tasks (IDs 51..=250) preserved; oldest 50 (IDs 1..=50) evicted
    for expected_id in 51u64..=250 {
        assert!(
            studio.tasks.iter().any(|t| t.id == expected_id),
            "Newest historical task {expected_id} must be preserved"
        );
    }
    for evicted_id in 1u64..=50 {
        assert!(
            !studio.tasks.iter().any(|t| t.id == evicted_id),
            "Oldest historical task {evicted_id} must be evicted"
        );
    }

    // Transitioning an active task (1001) to terminal via apply_conversion_outcome also trims
    // so completed/failed history stays capped at MAX_TASK_HISTORY (oldest remaining 51 evicted).
    studio.apply_conversion_outcome(
        1001,
        Path::new("/books/Active1001.epub"),
        None,
        ConversionOutcome::Finished(ConversionResult {
            output_path: PathBuf::from("/books/Active1001.kfx"),
            total_bytes: 1024,
            synced_to_device: false,
            synced_device_path: None,
            sync_error: None,
            word_wise_glosses: None,
            word_wise_error: None,
            sdr_error: None,
            warnings: Vec::new(),
        }),
    );
    assert_eq!(studio.tasks.len(), MAX_TASK_HISTORY + 4);
    assert!(studio.tasks.iter().any(|t| t.id == 1001));
    assert!(
        !studio.tasks.iter().any(|t| t.id == 51),
        "Task 51 should be evicted when active task 1001 transitions to completed"
    );
}

#[test]
fn test_cancel_batch_does_not_cancel_popped_drop_task() {
    let mut studio = KindleStudio::new_for_test();
    studio.batch_generation = 1;
    studio.push_task_bounded(ConversionTask {
        id: 10,
        filename: "BatchBook.epub".into(),
        file_size_str: "1 MB".into(),
        status: TaskStatus::Queued,
        progress: 0.0,
        word_wise: true,
        origin: TaskOrigin::Batch(1),
    });
    // Simulate a DropJob popped from drop_queue before transitioning to Converting
    studio.push_task_bounded(ConversionTask {
        id: 11,
        filename: "DropBook.epub".into(),
        file_size_str: "2 MB".into(),
        status: TaskStatus::Queued,
        progress: 0.0,
        word_wise: true,
        origin: TaskOrigin::Drop,
    });

    studio.cancel_batch_state();

    let batch_task = studio.tasks.iter().find(|t| t.id == 10).unwrap();
    assert!(matches!(batch_task.status, TaskStatus::Failed(_)));

    let drop_task = studio.tasks.iter().find(|t| t.id == 11).unwrap();
    assert_eq!(
        drop_task.status,
        TaskStatus::Queued,
        "Popped drop task must NOT be cancelled by cancel_batch_state"
    );
}

#[test]
fn test_duplicate_inflight_path_deduplicated_across_batch_and_drop() {
    let temp = tempfile::tempdir().unwrap();
    let epub_a = temp.path().join("BookA.epub");
    let epub_b = temp.path().join("BookB.epub");
    std::fs::write(&epub_a, b"EPUB_A").unwrap();
    std::fs::write(&epub_b, b"EPUB_B").unwrap();

    let mut studio = KindleStudio::new_for_test();
    studio.folder_state.items = vec![dummy_item(1, epub_a.clone(), true)];

    let prep = studio.try_prepare_batch_run(false).unwrap();
    assert_eq!(studio.tasks.len(), 1);

    // Attempting to enqueue the same EPUB via drop queue or single convert must skip/reject it
    let to_spawn = studio
        .enqueue_drop_jobs_state(
            vec![drop_item(epub_a.clone(), None)],
            ConversionSettings::default(),
        )
        .unwrap();
    assert_eq!(to_spawn, 0);
    assert_eq!(studio.tasks.len(), 1);
    assert!(studio.status_message.is_some());
    assert!(
        studio
            .try_prepare_single_convert(&epub_a, None, false)
            .is_err()
    );

    // Symlink pointing to the same canonical EPUB is also deduplicated across drop and single convert
    #[cfg(unix)]
    {
        let link_a = temp.path().join("BookA_link.epub");
        std::os::unix::fs::symlink(&epub_a, &link_a).unwrap();
        let link_canon = canonicalize_path_fallback(&link_a);
        assert_eq!(link_canon, canonicalize_path_fallback(&epub_a));
        assert_eq!(
            studio
                .enqueue_drop_jobs_state(
                    vec![(link_a.clone(), link_canon.clone(), None)],
                    ConversionSettings::default(),
                )
                .unwrap(),
            0
        );
        assert!(
            studio
                .try_prepare_single_convert(&link_a, Some(&link_canon), false)
                .is_err()
        );
    }

    // Distinct EPUB via drop queue is accepted
    let spawned_b = studio
        .enqueue_drop_jobs_state(
            vec![drop_item(epub_b.clone(), None)],
            ConversionSettings::default(),
        )
        .unwrap();
    assert_eq!(spawned_b, 1);
    assert_eq!(studio.tasks.len(), 2);

    // Duplicate drop of BookB is skipped
    let dup_b = studio
        .enqueue_drop_jobs_state(
            vec![drop_item(epub_b.clone(), None)],
            ConversionSettings::default(),
        )
        .unwrap();
    assert_eq!(dup_b, 0);
    assert_eq!(studio.tasks.len(), 2);

    // Completing BookA removes it from active_conversion_paths so re-enqueue works
    let task_a_id = studio
        .tasks
        .iter()
        .find(|t| t.filename == "BookA.epub")
        .unwrap()
        .id;
    studio.apply_conversion_outcome(
        task_a_id,
        &epub_a,
        Some(prep.run_generation),
        ConversionOutcome::Cancelled,
    );
    studio.batch_active_workers = 0;
    studio.batch_cancel_token = None;
    studio.batch_queue = None;
    let re_spawn = studio
        .enqueue_drop_jobs_state(
            vec![drop_item(epub_a.clone(), None)],
            ConversionSettings::default(),
        )
        .unwrap();
    assert!(re_spawn >= 1);
    assert_eq!(studio.tasks.len(), 3);

    // Failing BookA also clears active_conversion_paths so re-enqueue works
    let task_a2_id = studio.tasks[0].id;
    studio.apply_conversion_outcome(
        task_a2_id,
        &epub_a,
        None,
        ConversionOutcome::Failed("mock failure".into()),
    );
    assert!(
        studio
            .enqueue_drop_jobs_state(
                vec![drop_item(epub_a.clone(), None)],
                ConversionSettings::default()
            )
            .is_ok()
    );
    assert_eq!(studio.tasks.len(), 4);

    // Finishing BookA also clears active_conversion_paths
    let task_a3_id = studio.tasks[0].id;
    studio.apply_conversion_outcome(
        task_a3_id,
        &epub_a,
        None,
        ConversionOutcome::Finished(ConversionResult {
            output_path: temp.path().join("BookA.kfx"),
            total_bytes: 512,
            synced_to_device: false,
            synced_device_path: None,
            sync_error: None,
            word_wise_glosses: None,
            word_wise_error: None,
            sdr_error: None,
            warnings: Vec::new(),
        }),
    );
    assert!(
        studio
            .try_prepare_single_convert(&epub_a, None, false)
            .is_ok()
    );

    // Enqueuing via symlink tracks active_canonical_by_raw and cleans up both maps on outcome
    #[cfg(unix)]
    {
        studio.folder_state.items[0].status = LocalEpubStatus::Unconverted;
        let tasks_before = studio.tasks.len();
        let link_a = temp.path().join("BookA_link.epub");
        let link_canon = canonicalize_path_fallback(&link_a);
        studio
            .enqueue_drop_jobs_state(
                vec![(link_a.clone(), link_canon.clone(), None)],
                ConversionSettings::default(),
            )
            .unwrap();
        assert_eq!(studio.tasks.len(), tasks_before + 1);
        assert_eq!(studio.tasks[0].filename, "BookA_link.epub");
        assert_eq!(
            studio.active_canonical_by_raw.get(&link_a),
            Some(&link_canon)
        );
        assert!(studio.active_conversion_paths.contains(&link_canon));
        assert!(
            studio
                .try_prepare_single_convert(&epub_a, None, false)
                .is_err()
        );
        let link_task_id = studio.tasks[0].id;
        studio.apply_conversion_outcome(link_task_id, &link_a, None, ConversionOutcome::Cancelled);
        assert!(!studio.active_canonical_by_raw.contains_key(&link_a));
        assert!(!studio.active_conversion_paths.contains(&link_canon));
        assert!(
            studio
                .try_prepare_single_convert(&epub_a, None, false)
                .is_ok()
        );
    }
}

#[test]
fn test_manual_refresh_coalescing_and_eject_clears_pending_refresh() {
    let mut studio = KindleStudio::new_for_test();
    studio.device = DeviceStatus {
        connected: true,
        model: "Kindle".into(),
        path: Some(PathBuf::from("/kindle/documents")),
        root_path: Some(PathBuf::from("/kindle")),
        used_gb: 1.0,
        total_gb: 8.0,
    };

    let gen1 = studio.try_begin_refresh_state(false).unwrap();
    assert_eq!(studio.active_refresh_generation, Some(gen1));
    assert!(studio.device_refresh_in_flight);

    // Background tab switch (clear_status=false) while in-flight does NOT set pending_manual_refresh
    assert!(studio.try_begin_refresh_state(false).is_none());
    assert!(!studio.pending_manual_refresh);

    // Manual refresh (clear_status=true) while in-flight sets pending_manual_refresh
    assert!(studio.try_begin_refresh_state(true).is_none());
    assert!(studio.pending_manual_refresh);

    // Beginning eject clears in-flight refresh state and pending_manual_refresh
    studio.try_begin_eject().unwrap();
    assert!(studio.eject_in_progress);
    assert!(!studio.device_refresh_in_flight);
    assert!(!studio.pending_manual_refresh);
    assert!(studio.active_refresh_generation.is_none());
    assert!(studio.try_begin_refresh_state(true).is_none());
}

#[test]
fn test_select_folder_guard_preserves_current_folder_during_batch() {
    let mut studio = KindleStudio::new_for_test();
    let orig_dir = PathBuf::from("/books/original");
    let new_dir = PathBuf::from("/books/new_folder");
    studio.folder_state.current_folder = Some(orig_dir.clone());
    studio.folder_state.items = vec![dummy_item(1, orig_dir.join("A.epub"), true)];

    let _prep = studio.try_prepare_batch_run(false).unwrap();
    let err = studio
        .try_set_selected_folder(new_dir)
        .expect_err("select_folder must be rejected while batch conversion is active");
    assert!(err.contains("conversion is in progress"));
    assert_eq!(studio.folder_state.current_folder, Some(orig_dir));
}

#[test]
fn test_sync_bumps_device_refresh_generation_rejecting_stale_refresh() {
    let mut studio = KindleStudio::new_for_test();
    studio.device = DeviceStatus {
        connected: true,
        model: "Kindle".into(),
        path: Some(PathBuf::from("/kindle/documents")),
        root_path: Some(PathBuf::from("/kindle")),
        used_gb: 1.0,
        total_gb: 8.0,
    };
    let stale_gen = studio.try_begin_refresh_state(false).unwrap();
    assert!(studio.device_refresh_in_flight);

    // Manual refresh while in-flight coalesces into pending_manual_refresh
    assert!(studio.try_begin_refresh_state(true).is_none());
    assert!(studio.pending_manual_refresh);

    // Sync finishes and bumps device_refresh_generation
    studio.push_task_bounded(ConversionTask {
        id: 50,
        filename: "Synced.epub".into(),
        file_size_str: "1 MB".into(),
        status: TaskStatus::Syncing,
        progress: 0.95,
        word_wise: false,
        origin: TaskOrigin::Drop,
    });
    studio.apply_conversion_outcome(
        50,
        Path::new("/books/Synced.epub"),
        None,
        ConversionOutcome::Finished(ConversionResult {
            output_path: PathBuf::from("/books/Synced.kfx"),
            total_bytes: 2048,
            synced_to_device: true,
            synced_device_path: Some(PathBuf::from("/kindle/documents/Synced.kfx")),
            sync_error: None,
            word_wise_glosses: None,
            word_wise_error: None,
            sdr_error: None,
            warnings: Vec::new(),
        }),
    );
    assert!(studio.device_refresh_generation > stale_gen);

    // Stale refresh completing afterwards must be rejected and preserve newly synced file
    assert!(!studio.apply_device_refresh_result(
        stale_gen,
        studio.device.clone(),
        Vec::new(),
        false,
    ));
    assert_eq!(studio.files.len(), 1);
    assert_eq!(studio.files[0].name, "Synced.kfx");
}

#[test]
fn test_delete_updates_folder_item_status_from_on_device() {
    let temp = tempfile::tempdir().unwrap();
    let epub_unconverted = temp.path().join("OnlyDevice.epub");
    let epub_local_kfx = temp.path().join("AlsoLocal.epub");
    let local_kfx = temp.path().join("AlsoLocal.kfx");
    std::fs::write(&epub_unconverted, b"EPUB1").unwrap();
    std::fs::write(&epub_local_kfx, b"EPUB2").unwrap();
    std::fs::write(&local_kfx, b"KFX2").unwrap();

    let dev_path_1 = PathBuf::from("/kindle/documents/OnlyDevice.kfx");
    let dev_path_2 = PathBuf::from("/kindle/documents/AlsoLocal.kfx");

    let mut studio = KindleStudio::new_for_test();
    studio.device = DeviceStatus {
        connected: true,
        model: "Kindle Paperwhite".into(),
        path: Some(PathBuf::from("/kindle/documents")),
        root_path: Some(PathBuf::from("/kindle")),
        used_gb: 2.0,
        total_gb: 8.0,
    };
    studio.files = vec![
        KindleFile {
            name: "OnlyDevice.kfx".into(),
            title: "OnlyDevice".into(),
            author: "Author".into(),
            format: "KFX".into(),
            size_formatted: "1 MB".into(),
            size_bytes: 1024,
            modified: "Just now".into(),
            modified_timestamp: 10,
            full_path: dev_path_1.clone(),
            has_word_wise: false,
            has_sdr: true,
        },
        KindleFile {
            name: "AlsoLocal.kfx".into(),
            title: "AlsoLocal".into(),
            author: "Author".into(),
            format: "KFX".into(),
            size_formatted: "1 MB".into(),
            size_bytes: 1024,
            modified: "Just now".into(),
            modified_timestamp: 10,
            full_path: dev_path_2.clone(),
            has_word_wise: false,
            has_sdr: true,
        },
    ];
    let mut item1 = dummy_item(1, epub_unconverted, false);
    item1.status = LocalEpubStatus::OnDevice;
    let mut item2 = dummy_item(2, epub_local_kfx, false);
    item2.status = LocalEpubStatus::OnDevice;
    studio.folder_state.items = vec![item1, item2];

    let gen_before = studio.device_refresh_generation;
    let updated_dev = DeviceStatus {
        used_gb: 1.5,
        ..studio.device.clone()
    };
    let existing_local_kfx = HashSet::from([local_kfx]);
    studio.apply_device_delete_success(
        &dev_path_1,
        "OnlyDevice.kfx",
        updated_dev,
        &existing_local_kfx,
    );
    assert!(studio.device_refresh_generation > gen_before);
    assert_eq!(
        studio.folder_state.items[0].status,
        LocalEpubStatus::Unconverted
    );
    assert_eq!(
        studio.folder_state.items[1].status,
        LocalEpubStatus::OnDevice
    );
    assert!((studio.device.used_gb - 1.5).abs() < 1e-6);

    // Deleting second book transitions to ConvertedLocal (because local .kfx is in existing_local_kfx),
    // and disconnected new_device updates studio.device.connected to false.
    studio.apply_device_delete_success(
        &dev_path_2,
        "AlsoLocal.kfx",
        DeviceStatus::default(),
        &existing_local_kfx,
    );
    assert_eq!(
        studio.folder_state.items[1].status,
        LocalEpubStatus::ConvertedLocal
    );
    assert!(!studio.device.connected);
    assert!(studio.files.is_empty());
}

#[test]
fn test_single_convert_and_drop_queue_status_transitions() {
    let mut studio = KindleStudio::new_for_test();
    let epub_path = PathBuf::from("/books/QueuedBook.epub");
    let symlink_path = PathBuf::from("/incoming/QueuedBook_link.epub");
    studio.folder_state.items = vec![dummy_item(1, epub_path.clone(), false)];
    let epoch_0 = studio.folder_data_epoch;

    // 1. try_prepare_single_convert must NOT mutate item.status or bump folder_data_epoch
    let (run_settings, norm, size_opt) = studio
        .try_prepare_single_convert(&epub_path, Some(&epub_path), false)
        .expect("Single convert should prepare");
    assert_eq!(
        studio.folder_state.items[0].status,
        LocalEpubStatus::Unconverted
    );
    assert_eq!(studio.folder_data_epoch, epoch_0);

    // 2. enqueue_drop_jobs_state transitions matching item to InQueue & bumps epoch (even if saturated)
    studio.drop_active_workers = super::MAX_DROP_WORKERS;
    let to_spawn = studio
        .enqueue_drop_jobs_state(
            vec![(epub_path.clone(), norm.clone(), size_opt.clone())],
            run_settings.clone(),
        )
        .expect("Enqueue while saturated should succeed");
    assert_eq!(to_spawn, 0);
    assert_eq!(studio.tasks[0].status, TaskStatus::Queued);
    assert_eq!(
        studio.folder_state.items[0].status,
        LocalEpubStatus::InQueue
    );
    assert!(studio.folder_data_epoch > epoch_0);

    // 2b. Cancelling directly from InQueue (direct path) resets back to Unconverted
    let queued_task_id = studio.tasks[0].id;
    studio.apply_conversion_outcome(
        queued_task_id,
        &epub_path,
        None,
        ConversionOutcome::Cancelled,
    );
    assert_eq!(
        studio.folder_state.items[0].status,
        LocalEpubStatus::Unconverted
    );

    // 3. Re-enqueue and verify mark_drop_job_started_state transitions both task and folder item
    studio
        .enqueue_drop_jobs_state(vec![(epub_path.clone(), norm, size_opt)], run_settings)
        .expect("Re-enqueue after InQueue cancel should succeed");
    assert_eq!(
        studio.folder_state.items[0].status,
        LocalEpubStatus::InQueue
    );

    let epoch_queued = studio.folder_data_epoch;
    let task_id = studio.tasks[0].id;
    studio.mark_drop_job_started_state(task_id, &epub_path);
    assert_eq!(studio.tasks[0].status, TaskStatus::Converting);
    assert!((studio.tasks[0].progress - 0.05).abs() < f32::EPSILON);
    assert_eq!(
        studio.folder_state.items[0].status,
        LocalEpubStatus::Processing {
            stage: "Starting...".into(),
            progress: 5,
        }
    );
    assert!(studio.folder_data_epoch > epoch_queued);

    // 4. Cancellation resets Processing back to Unconverted for direct path
    studio.apply_conversion_outcome(task_id, &epub_path, None, ConversionOutcome::Cancelled);
    assert_eq!(
        studio.folder_state.items[0].status,
        LocalEpubStatus::Unconverted
    );

    // 5. Symlink drop resolves canonical folder item across InQueue cancel, progress, and Processing cancel
    let epoch_before_link = studio.folder_data_epoch;
    studio
        .enqueue_drop_jobs_state(
            vec![(symlink_path.clone(), epub_path.clone(), Some("1 KB".into()))],
            ConversionSettings::default(),
        )
        .expect("Symlink drop enqueue should succeed");
    assert_eq!(
        studio.folder_state.items[0].status,
        LocalEpubStatus::InQueue
    );
    assert!(studio.folder_data_epoch > epoch_before_link);

    // 5a. Cancelling symlink drop directly from InQueue resets canonical item to Unconverted
    let link_queued_id = studio.tasks[0].id;
    studio.apply_conversion_outcome(
        link_queued_id,
        &symlink_path,
        None,
        ConversionOutcome::Cancelled,
    );
    assert_eq!(
        studio.folder_state.items[0].status,
        LocalEpubStatus::Unconverted
    );

    // 5b. Re-enqueue symlink drop, advance progress, and cancel from Processing
    studio
        .enqueue_drop_jobs_state(
            vec![(symlink_path.clone(), epub_path.clone(), Some("1 KB".into()))],
            ConversionSettings::default(),
        )
        .expect("Symlink drop re-enqueue should succeed");
    let link_task_id = studio.tasks[0].id;
    assert!(studio.apply_conversion_progress(link_task_id, &symlink_path, None, 0.42, "Packaging"));
    assert!(matches!(
        studio.folder_state.items[0].status,
        LocalEpubStatus::Processing { progress: 42, .. }
    ));

    studio.apply_conversion_outcome(
        link_task_id,
        &symlink_path,
        None,
        ConversionOutcome::Cancelled,
    );
    assert_eq!(
        studio.folder_state.items[0].status,
        LocalEpubStatus::Unconverted
    );
}

#[test]
fn test_apply_device_refresh_result_enrichment_precedence_and_sanitization() {
    let make_folder_item = |id: u64, filename: &str, title: &str, author: &str| LocalEpubItem {
        id,
        path: PathBuf::from(format!("/epubs/{filename}")),
        canonical_path: PathBuf::from(format!("/epubs/{filename}")),
        filename: filename.into(),
        title: title.into(),
        author: author.into(),
        file_size_bytes: 1024,
        file_size_str: "1 KB".into(),
        modified_timestamp: 100,
        modified_str: "Just now".into(),
        is_selected: false,
        status: LocalEpubStatus::Unconverted,
    };
    let make_device_file = |name: &str, title: &str, author: &str| KindleFile {
        name: name.into(),
        title: title.into(),
        author: author.into(),
        format: "KFX".into(),
        size_formatted: "1 KB".into(),
        size_bytes: 1024,
        modified: "Just now".into(),
        modified_timestamp: 100,
        full_path: PathBuf::from(format!("/kindle/documents/{name}")),
        has_word_wise: false,
        has_sdr: false,
    };

    let mut studio = KindleStudio::new_for_test();
    studio.device_refresh_generation = 7;
    studio.folder_state.items = vec![
        // Unknown-author folder item must be skipped even when placed first.
        make_folder_item(1, "Mystery.epub", "Mystery", "Unknown"),
        make_folder_item(2, "mystery.epub", "Mystery: Solved", "Jane Doe"),
        // Tier 3 (sanitized title) appears before Tier 2 (sanitized stem),
        // which appears before Tier 1 (raw stem) for "What If__ Answer".
        make_folder_item(3, "unrelated_a.epub", "What If?: Answer", "Tier3 Author"),
        make_folder_item(4, "What If?: Answer.epub", "Tier2 Title", "Tier2 Author"),
        make_folder_item(5, "what if__ answer.epub", "Tier1 Title", "Tier1 Author"),
        // Tier 3 vs Tier 2 for sanitized DOS reserved stem ("CON" -> "book_CON").
        make_folder_item(6, "unrelated_b.epub", "CON", "Title CON Author"),
        make_folder_item(7, "CON.epub", "Stem CON Title", "Stem CON Author"),
        // Sanitized title-only fallback (no stem match).
        make_folder_item(
            8,
            "xkcd_guide.epub",
            "What If?: Serious Scientific Answers",
            "Randall Munroe",
        ),
        // Existing known-author device file must never be overwritten.
        make_folder_item(9, "KnownBook.epub", "Local Title", "Local Author"),
    ];

    let files = vec![
        make_device_file("Mystery.kfx", "Mystery", "Unknown"),
        make_device_file("What If__ Answer.kfx", "What If__ Answer", "Unknown"),
        make_device_file("book_CON.kfx", "book_CON", "Unknown"),
        make_device_file(
            "What If__ Serious Scientific Answers.kfx",
            "What If__ Serious Scientific Answers",
            "Unknown",
        ),
        make_device_file("KnownBook.kfx", "Device Title", "Original Author"),
    ];

    assert!(studio.apply_device_refresh_result(7, DeviceStatus::default(), files, false));
    assert_eq!(studio.files.len(), 5);

    // 1. Skipped Unknown folder item and resolved to known-author item (case-insensitive).
    assert_eq!(studio.files[0].title, "Mystery: Solved");
    assert_eq!(studio.files[0].author, "Jane Doe");

    // 2. Strict precedence: Tier 1 (raw_stem_lower) wins over Tier 2 and Tier 3.
    assert_eq!(studio.files[1].title, "Tier1 Title");
    assert_eq!(studio.files[1].author, "Tier1 Author");

    // 3. Strict precedence: Tier 2 (sanitized_stem_lower) wins over Tier 3.
    assert_eq!(studio.files[2].title, "Stem CON Title");
    assert_eq!(studio.files[2].author, "Stem CON Author");

    // 4. Sanitized title matching enriches both title and author.
    assert_eq!(
        studio.files[3].title,
        "What If?: Serious Scientific Answers"
    );
    assert_eq!(studio.files[3].author, "Randall Munroe");

    // 5. Device files with author != "Unknown" remain untouched.
    assert_eq!(studio.files[4].title, "Device Title");
    assert_eq!(studio.files[4].author, "Original Author");
}

#[test]
fn test_apply_empty_incoming_path_feedback_and_active_guard() {
    let tmp = tempfile::tempdir().unwrap();
    let img_path = tmp.path().join("cover.jpg");
    std::fs::write(&img_path, b"JPG").unwrap();
    let empty_dir = tmp.path().join("empty_folder");
    std::fs::create_dir_all(&empty_dir).unwrap();

    let mut studio = KindleStudio::new_for_test();
    assert!(studio.apply_empty_incoming_path_feedback(&img_path));
    assert_eq!(
        studio.status_message,
        Some((
            "Skipped 'cover.jpg': only .epub files or folders containing .epub files are supported."
                .to_string(),
            false
        ))
    );

    assert!(studio.apply_empty_incoming_path_feedback(&empty_dir));
    assert_eq!(
        studio.status_message,
        Some((
            "No EPUB files found in folder 'empty_folder'.".to_string(),
            false
        ))
    );

    #[cfg(unix)]
    {
        let link_path = tmp.path().join("link.epub");
        std::os::unix::fs::symlink(&img_path, &link_path).unwrap();
        assert!(studio.apply_empty_incoming_path_feedback(&link_path));
        assert_eq!(
            studio.status_message,
            Some(("Skipped symlinked path 'link.epub'.".to_string(), false))
        );
    }

    // Active drop worker must prevent empty-drop feedback from clobbering status_message
    studio.status_message = Some(("Keep active status".to_string(), false));
    studio.drop_active_workers = 1;
    assert!(!studio.apply_empty_incoming_path_feedback(&img_path));
    assert_eq!(
        studio.status_message,
        Some(("Keep active status".to_string(), false))
    );
}

#[test]
fn test_duplicate_canonical_folder_items_transition_together() {
    let canon = PathBuf::from("/books/real/Novel.epub");
    let raw_a = PathBuf::from("/books/a/Novel.epub");
    let raw_b = PathBuf::from("/books/b/Novel.epub");

    let make_dup = |id: u64, path: PathBuf| -> LocalEpubItem {
        let mut item = dummy_item(id, path, true);
        item.canonical_path = canon.clone();
        item
    };

    let mut studio = KindleStudio::new_for_test();
    studio.folder_state.items = vec![make_dup(1, raw_a.clone()), make_dup(2, raw_b.clone())];

    let spawned = studio
        .enqueue_drop_jobs_state(
            vec![(raw_a.clone(), canon.clone(), Some("1 KB".into()))],
            ConversionSettings::default(),
        )
        .unwrap();
    assert_eq!(spawned, 1);
    assert_eq!(
        studio.folder_state.items[0].status,
        LocalEpubStatus::InQueue
    );
    assert_eq!(
        studio.folder_state.items[1].status,
        LocalEpubStatus::InQueue
    );

    // Sibling path must also be rejected while first canonical path is active
    assert!(
        studio
            .try_prepare_single_convert(&raw_b, Some(&canon), false)
            .is_err()
    );

    let task_id = studio.tasks[0].id;
    studio.mark_drop_job_started_state(task_id, &raw_a);
    assert!(matches!(
        studio.folder_state.items[0].status,
        LocalEpubStatus::Processing { progress: 5, .. }
    ));
    assert!(matches!(
        studio.folder_state.items[1].status,
        LocalEpubStatus::Processing { progress: 5, .. }
    ));

    assert!(studio.apply_conversion_progress(task_id, &raw_a, None, 0.5, "Packaging KFX"));
    assert!(matches!(
        studio.folder_state.items[0].status,
        LocalEpubStatus::Processing { progress: 50, .. }
    ));
    assert!(matches!(
        studio.folder_state.items[1].status,
        LocalEpubStatus::Processing { progress: 50, .. }
    ));

    studio.apply_conversion_outcome(
        task_id,
        &raw_a,
        None,
        ConversionOutcome::Finished(ConversionResult {
            output_path: PathBuf::from("/books/real/Novel.kfx"),
            word_wise_glosses: None,
            word_wise_error: None,
            sdr_error: None,
            warnings: Vec::new(),
            synced_to_device: false,
            synced_device_path: None,
            sync_error: None,
            total_bytes: 1234,
        }),
    );
    assert_eq!(
        studio.folder_state.items[0].status,
        LocalEpubStatus::ConvertedLocal
    );
    assert_eq!(
        studio.folder_state.items[1].status,
        LocalEpubStatus::ConvertedLocal
    );

    // Also verify Failed and Cancelled clear all duplicate canonical siblings
    studio.folder_state.items[0].status = LocalEpubStatus::InQueue;
    studio.folder_state.items[1].status = LocalEpubStatus::InQueue;
    let task_fail = studio.allocate_task_id();
    studio.push_task_bounded(ConversionTask {
        id: task_fail,
        filename: "Novel.epub".into(),
        file_size_str: "1 KB".into(),
        status: TaskStatus::Converting,
        progress: 0.2,
        word_wise: false,
        origin: TaskOrigin::Drop,
    });
    studio.apply_conversion_outcome(
        task_fail,
        &raw_a,
        None,
        ConversionOutcome::Failed("boom".into()),
    );
    assert!(matches!(
        studio.folder_state.items[0].status,
        LocalEpubStatus::Error(_)
    ));
    assert!(matches!(
        studio.folder_state.items[1].status,
        LocalEpubStatus::Error(_)
    ));

    studio.folder_state.items[0].status = LocalEpubStatus::InQueue;
    studio.folder_state.items[1].status = LocalEpubStatus::Processing {
        stage: "Starting...".into(),
        progress: 5,
    };
    let task_cancel = studio.allocate_task_id();
    studio.push_task_bounded(ConversionTask {
        id: task_cancel,
        filename: "Novel.epub".into(),
        file_size_str: "1 KB".into(),
        status: TaskStatus::Converting,
        progress: 0.2,
        word_wise: false,
        origin: TaskOrigin::Drop,
    });
    studio.apply_conversion_outcome(task_cancel, &raw_a, None, ConversionOutcome::Cancelled);
    assert_eq!(
        studio.folder_state.items[0].status,
        LocalEpubStatus::Unconverted
    );
    assert_eq!(
        studio.folder_state.items[1].status,
        LocalEpubStatus::Unconverted
    );
}

#[test]
fn test_device_refresh_guard_and_eject_guard_raii_drop_semantics() {
    use super::{DeviceRefreshGuard, EjectGuard};
    use std::cell::RefCell;
    use std::rc::Rc;

    let studio = Rc::new(RefCell::new(KindleStudio::new_for_test()));

    // 1. Armed DeviceRefreshGuard drop rolls back matching generation
    let gen1 = studio
        .borrow_mut()
        .try_begin_refresh_state(true)
        .expect("initial refresh must start");
    {
        let _guard = DeviceRefreshGuard::new_for_test(Rc::clone(&studio), gen1);
        assert!(studio.borrow().device_refresh_in_flight);
        assert_eq!(studio.borrow().active_refresh_generation, Some(gen1));
    }
    assert!(!studio.borrow().device_refresh_in_flight);
    assert_eq!(studio.borrow().active_refresh_generation, None);

    // 2. Armed stale DeviceRefreshGuard drop does NOT clobber newer active generation
    let gen2 = studio
        .borrow_mut()
        .try_begin_refresh_state(true)
        .expect("second refresh must start");
    {
        let _stale_guard = DeviceRefreshGuard::new_for_test(Rc::clone(&studio), gen1);
    }
    assert!(studio.borrow().device_refresh_in_flight);
    assert_eq!(studio.borrow().active_refresh_generation, Some(gen2));

    // 3. Disarmed DeviceRefreshGuard drop leaves state untouched
    {
        let mut guard = DeviceRefreshGuard::new_for_test(Rc::clone(&studio), gen2);
        guard.disarm();
    }
    assert!(studio.borrow().device_refresh_in_flight);
    assert_eq!(studio.borrow().active_refresh_generation, Some(gen2));

    // 4. Armed EjectGuard drop clears eject_in_progress and bumps device_refresh_generation
    {
        let mut s = studio.borrow_mut();
        s.eject_in_progress = true;
        s.device_refresh_generation = 10;
    }
    {
        let _guard = EjectGuard::new_for_test(Rc::clone(&studio));
    }
    assert!(!studio.borrow().eject_in_progress);
    assert_eq!(studio.borrow().device_refresh_generation, 11);

    // 5. Disarmed EjectGuard drop does not clear eject_in_progress or bump generation
    studio.borrow_mut().eject_in_progress = true;
    {
        let mut guard = EjectGuard::new_for_test(Rc::clone(&studio));
        guard.disarm();
    }
    assert!(studio.borrow().eject_in_progress);
    assert_eq!(studio.borrow().device_refresh_generation, 11);
}
