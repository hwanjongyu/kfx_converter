//! State Management & Kindle Hardware Discovery for GPUI

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioTab {
    DualPane,
    Convert,
    LocalFolder,
    Explorer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConverterMode {
    DropQueue,
    FolderBrowser,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalEpubStatus {
    Unconverted,
    InQueue,
    Processing { stage: String, progress: u8 },
    ConvertedLocal,
    OnDevice,
    Error(String),
}

impl LocalEpubStatus {
    pub fn priority(&self) -> u8 {
        match self {
            LocalEpubStatus::Unconverted => 0,
            LocalEpubStatus::InQueue => 1,
            LocalEpubStatus::Processing { .. } => 2,
            LocalEpubStatus::ConvertedLocal => 3,
            LocalEpubStatus::OnDevice => 4,
            LocalEpubStatus::Error(_) => 5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EpubSortField {
    #[default]
    Title,
    Author,
    DateModified,
    FileSize,
    Status,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortDirection {
    #[default]
    Ascending,
    Descending,
}

impl SortDirection {
    pub fn toggle(&self) -> Self {
        match self {
            Self::Ascending => Self::Descending,
            Self::Descending => Self::Ascending,
        }
    }

    pub fn symbol(&self) -> &'static str {
        match self {
            Self::Ascending => "▲",
            Self::Descending => "▼",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BatchProgressState {
    pub total_tasks: usize,
    pub completed_tasks: usize,
    pub failed_tasks: usize,
    pub active_tasks: usize,
    pub current_filename: String,
    pub current_stage: String,
    pub is_sync: bool,
    pub is_cancelled: bool,
}

impl BatchProgressState {
    pub fn overall_progress(&self) -> f32 {
        if self.total_tasks == 0 {
            0.0
        } else {
            let finished = self
                .completed_tasks
                .saturating_add(self.failed_tasks)
                .min(self.total_tasks);
            (finished as f32 / self.total_tasks as f32).clamp(0.0, 1.0)
        }
    }

    pub fn overall_percentage(&self) -> u8 {
        (self.overall_progress() * 100.0).round() as u8
    }
}

/// Outcome of a single conversion task used to synchronize tasks, local folder items,
/// batch progress counters, and Kindle device state through a unified path.
#[derive(Debug, Clone)]
pub enum ConversionOutcome {
    Finished(ConversionResult),
    Failed(String),
    Cancelled,
}

/// Formats conversion or synchronization error messages cleanly with context,
/// collapsing embedded newlines and clamping on UTF-8 char boundaries without panicking.
pub fn format_task_error(context: &str, err: &str) -> String {
    const MAX_ERROR_CHARS: usize = 160;
    let normalized: String = err.split_whitespace().collect::<Vec<_>>().join(" ");
    let body = if normalized.is_empty() {
        "Unknown error".to_string()
    } else {
        normalized
    };

    let prefix = context.trim();
    let combined = if prefix.is_empty()
        || body
            .get(..prefix.len() + 1)
            .is_some_and(|head| head.eq_ignore_ascii_case(&format!("{prefix}:")))
    {
        body
    } else {
        format!("{prefix}: {body}")
    };

    if combined.chars().count() <= MAX_ERROR_CHARS {
        combined
    } else {
        let mut out: String = combined.chars().take(MAX_ERROR_CHARS - 3).collect();
        out.push_str("...");
        out
    }
}

/// Strips Windows verbatim `\\?\` prefixes (`\\?\UNC\server\share` -> `\\server\share`
/// and `\\?\C:\...` -> `C:\...`).
#[cfg(any(windows, test))]
pub(crate) fn strip_windows_extended_prefix(canon: PathBuf) -> PathBuf {
    let raw = canon.to_string_lossy();
    if let Some(unc_tail) = raw.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{}", unc_tail))
    } else if let Some(stripped) = raw.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        canon
    }
}

/// Resolves and validates an output folder target for launching the OS file manager.
///
/// Accepts either an existing directory or an existing file (resolving to its parent directory),
/// canonicalizes the directory, strips Windows verbatim `\\?\` prefixes where safe, and ensures
/// the resolved path never begins with `-`.
pub fn resolve_output_folder_target(path: &Path) -> Result<PathBuf, String> {
    if path.as_os_str().is_empty() {
        return Err("Output path is empty.".to_string());
    }

    let dir = if path.is_file() {
        path.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .ok_or_else(|| "Output file has no parent folder.".to_string())?
    } else if path.is_dir() {
        path
    } else {
        return Err(format!("Output folder does not exist: {}", path.display()));
    };

    if !dir.is_dir() {
        return Err(format!("Target is not a directory: {}", dir.display()));
    }

    let canon = std::fs::canonicalize(dir)
        .map_err(|e| format!("Failed to resolve output folder '{}': {}", dir.display(), e))?;

    if !canon.is_dir() {
        return Err(format!(
            "Resolved target is not a directory: {}",
            canon.display()
        ));
    }

    #[cfg(windows)]
    let resolved = strip_windows_extended_prefix(canon);
    #[cfg(not(windows))]
    let resolved = canon;

    if resolved.to_string_lossy().starts_with('-') {
        return Err("Refusing to open folder path starting with '-'.".to_string());
    }

    Ok(resolved)
}

/// Collects lowercase `.kfx` file stems present in `doc_dir` (including author subfolders
/// up to depth 3) via `KindleSync::scan_device_files`, acquiring `DEVICE_SYNC_LOCK` and
/// skipping symlinks, hidden directories, and `.sdr` sidecars.
pub fn collect_device_kfx_stems(doc_dir: &Path) -> std::collections::HashSet<String> {
    kfx_converter::KindleSync::scan_device_files(doc_dir)
        .into_iter()
        .filter(|f| f.format.eq_ignore_ascii_case("KFX"))
        .filter_map(|f| {
            f.full_path
                .file_stem()
                .and_then(|s| s.to_str())
                .map(|stem| stem.to_lowercase())
        })
        .collect()
}

/// Canonicalizes a path off the UI thread, falling back to the raw path on error.
pub fn canonicalize_path_fallback(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

#[derive(Debug, Clone)]
pub struct LocalEpubItem {
    pub id: u64,
    pub path: PathBuf,
    pub canonical_path: PathBuf,
    pub filename: String,
    pub title: String,
    pub author: String,
    pub file_size_bytes: u64,
    pub file_size_str: String,
    pub modified_timestamp: u64,
    pub modified_str: String,
    pub is_selected: bool,
    pub status: LocalEpubStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScanPhase {
    Discovering {
        found_files: usize,
    },
    ReadingMetadata {
        processed: usize,
        total: usize,
        current_file: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanProgressState {
    pub phase: ScanPhase,
}

impl ScanProgressState {
    pub fn discovering() -> Self {
        Self {
            phase: ScanPhase::Discovering { found_files: 0 },
        }
    }

    pub fn fraction(&self) -> f32 {
        match &self.phase {
            ScanPhase::Discovering { .. } => 0.0,
            ScanPhase::ReadingMetadata {
                processed, total, ..
            } => {
                if *total == 0 {
                    1.0
                } else {
                    (*processed as f32 / *total as f32).clamp(0.0, 1.0)
                }
            }
        }
    }

    pub fn percentage(&self) -> u8 {
        (self.fraction() * 100.0).round() as u8
    }
}

#[derive(Debug, Clone)]
pub struct LocalFolderState {
    pub current_folder: Option<PathBuf>,
    pub recursive_scan: bool,
    pub items: Vec<LocalEpubItem>,
    pub search_query: String,
    pub filter_status: Option<String>,
    pub is_scanning: bool,
    pub scan_progress: Option<ScanProgressState>,
    pub scan_generation: u64,
    pub batch_progress: Option<BatchProgressState>,
    pub sort_field: EpubSortField,
    pub sort_direction: SortDirection,
}

impl Default for LocalFolderState {
    fn default() -> Self {
        Self {
            current_folder: None,
            recursive_scan: true,
            items: Vec::new(),
            search_query: String::new(),
            filter_status: None,
            is_scanning: false,
            scan_progress: None,
            scan_generation: 0,
            batch_progress: None,
            sort_field: EpubSortField::Title,
            sort_direction: SortDirection::Ascending,
        }
    }
}

/// Compares two strings case-insensitively with zero heap allocations.
pub fn case_insensitive_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.chars()
        .flat_map(char::to_lowercase)
        .cmp(b.chars().flat_map(char::to_lowercase))
}

/// Compares author names case-insensitively while placing `"Unknown"` last.
pub fn compare_authors_unknown_last(a: &str, b: &str) -> std::cmp::Ordering {
    let a_unknown = a.eq_ignore_ascii_case("unknown");
    let b_unknown = b.eq_ignore_ascii_case("unknown");
    match (a_unknown, b_unknown) {
        (true, false) => std::cmp::Ordering::Greater,
        (false, true) => std::cmp::Ordering::Less,
        _ => case_insensitive_cmp(a, b),
    }
}

/// Checks whether `haystack` contains `needle_lower` case-insensitively with zero heap allocations.
///
/// Uses an ASCII byte-window fast path when both inputs are ASCII and falls back to
/// cloned Unicode lowercase iterators for multi-byte UTF-8 inputs.
pub fn contains_ascii_or_unicode_icase(haystack: &str, needle_lower: &str) -> bool {
    if needle_lower.is_empty() {
        return true;
    }
    if haystack.is_ascii() && needle_lower.is_ascii() {
        let h = haystack.as_bytes();
        let n = needle_lower.as_bytes();
        return h.len() >= n.len() && h.windows(n.len()).any(|w| w.eq_ignore_ascii_case(n));
    }

    let to_lower: fn(char) -> std::char::ToLowercase = char::to_lowercase;
    let mut needle_iter = needle_lower.chars().flat_map(to_lower);
    let Some(first) = needle_iter.next() else {
        return true;
    };

    let mut hay_iter = haystack.chars().flat_map(to_lower);
    while let Some(hc) = hay_iter.next() {
        if hc == first {
            let mut h_rest = hay_iter.clone();
            let mut matched = true;
            for nc in needle_iter.clone() {
                if h_rest.next() != Some(nc) {
                    matched = false;
                    break;
                }
            }
            if matched {
                return true;
            }
        }
    }
    false
}

impl LocalFolderState {
    pub fn sorted_and_filtered_indices(&self) -> Vec<usize> {
        let search_lower = if self.search_query.is_empty() {
            String::new()
        } else {
            self.search_query.to_lowercase()
        };
        let filter_status = self.filter_status.as_deref();

        let mut indices: Vec<usize> = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                if !search_lower.is_empty()
                    && !contains_ascii_or_unicode_icase(&item.title, &search_lower)
                    && !contains_ascii_or_unicode_icase(&item.author, &search_lower)
                    && !contains_ascii_or_unicode_icase(&item.filename, &search_lower)
                {
                    return false;
                }
                if let Some(st) = filter_status {
                    match st {
                        "unconverted" => item.status == LocalEpubStatus::Unconverted,
                        "in_queue" => item.status == LocalEpubStatus::InQueue,
                        "converted" => item.status == LocalEpubStatus::ConvertedLocal,
                        "on_device" => item.status == LocalEpubStatus::OnDevice,
                        _ => true,
                    }
                } else {
                    true
                }
            })
            .map(|(idx, _)| idx)
            .collect();

        indices.sort_by(|&a_idx, &b_idx| {
            let a = &self.items[a_idx];
            let b = &self.items[b_idx];

            let cmp = match self.sort_field {
                EpubSortField::Title => case_insensitive_cmp(&a.title, &b.title),
                EpubSortField::Author => compare_authors_unknown_last(&a.author, &b.author),
                EpubSortField::DateModified => a.modified_timestamp.cmp(&b.modified_timestamp),
                EpubSortField::FileSize => a.file_size_bytes.cmp(&b.file_size_bytes),
                EpubSortField::Status => a.status.priority().cmp(&b.status.priority()),
            };

            let ordered_cmp = match self.sort_direction {
                SortDirection::Ascending => cmp,
                SortDirection::Descending => cmp.reverse(),
            };

            ordered_cmp
                .then_with(|| a.title.cmp(&b.title))
                .then_with(|| a.id.cmp(&b.id))
        });

        indices
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskStatus {
    Queued,
    Converting,
    Syncing,
    Completed,
    ConvertedLocalOnly,
    SyncFailed(String),
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskOrigin {
    Batch(u64),
    Drop,
}

#[derive(Debug, Clone)]
pub struct ConversionTask {
    pub id: u64,
    pub filename: String,
    pub file_size_str: String,
    pub status: TaskStatus,
    pub progress: f32, // 0.0 to 1.0
    pub word_wise: bool,
    pub origin: TaskOrigin,
}

pub type KindleFile = kfx_converter::KindleBookFile;

#[derive(Debug, Clone)]
pub struct DeviceStatus {
    pub connected: bool,
    pub model: String,
    pub path: Option<PathBuf>,
    pub root_path: Option<PathBuf>,
    pub used_gb: f32,
    pub total_gb: f32,
}

impl Default for DeviceStatus {
    fn default() -> Self {
        Self {
            connected: false,
            model: "Kindle Disconnected".into(),
            path: None,
            root_path: None,
            used_gb: 0.0,
            total_gb: 0.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ConversionSettings {
    pub content_type: String, // "EBOK" or "PDOC"
    pub word_wise: bool,
    pub auto_deploy: bool,
}

impl Default for ConversionSettings {
    fn default() -> Self {
        Self {
            content_type: "EBOK".into(),
            word_wise: true,
            auto_deploy: true,
        }
    }
}

pub(crate) fn device_status_from_info(
    info: Option<kfx_converter::sync::KindleDeviceInfo>,
) -> DeviceStatus {
    if let Some(info) = info {
        DeviceStatus {
            connected: true,
            model: info.model_name,
            path: Some(info.documents_dir),
            root_path: Some(info.root),
            used_gb: info.used_gb,
            total_gb: info.total_gb,
        }
    } else {
        DeviceStatus::default()
    }
}

/// Discovers connected Kindle devices on Linux (GVFS MTP and USB Mass Storage).
pub fn detect_kindle_device() -> DeviceStatus {
    device_status_from_info(kfx_converter::KindleSync::detect_device_info())
}

pub use kfx_converter::{format_file_size, format_relative_time};

/// Applies a unified conversion outcome across `tasks`, `folder_items`, `batch_progress`,
/// `device_files`, and `status_message` so batch and single-file runs share identical state transitions.
#[allow(clippy::too_many_arguments)]
pub fn apply_conversion_outcome_to_state(
    tasks: &mut [ConversionTask],
    folder_items: &mut [LocalEpubItem],
    mut batch_progress: Option<&mut BatchProgressState>,
    device_files: &mut Vec<KindleFile>,
    device: &DeviceStatus,
    status_message: &mut Option<(String, bool)>,
    task_id: u64,
    target_path: &Path,
    outcome: ConversionOutcome,
) {
    let was_pending = tasks.iter().find(|t| t.id == task_id).is_some_and(|t| {
        matches!(
            t.status,
            TaskStatus::Queued | TaskStatus::Converting | TaskStatus::Syncing
        )
    });

    let target_canon: Option<PathBuf> = (!target_path.as_os_str().is_empty())
        .then(|| {
            folder_items
                .iter()
                .find(|i| i.path == target_path)
                .map(|i| i.canonical_path.clone())
        })
        .flatten()
        .filter(|c| !c.as_os_str().is_empty());
    let matches_target = |item: &LocalEpubItem| {
        item.path == target_path
            || target_canon
                .as_ref()
                .is_some_and(|c| item.canonical_path == *c)
    };

    match outcome {
        ConversionOutcome::Finished(res) => {
            if let Some(ref ww_err) = res.word_wise_error {
                *status_message = Some((format_task_error("Word Wise", ww_err), true));
            } else if let Some(ref sdr_err) = res.sdr_error {
                *status_message = Some((format_task_error("Sidecar (.sdr)", sdr_err), true));
            } else if !res.synced_to_device
                && let Some(ref sync_err) = res.sync_error
            {
                *status_message = Some((format_task_error("Sync", sync_err), true));
            } else if !res.warnings.is_empty() {
                let summary = if res.warnings.len() == 1 {
                    format_task_error("Warning", &res.warnings[0])
                } else {
                    format_task_error(
                        "Warnings",
                        &format!(
                            "{} warnings (first: {})",
                            res.warnings.len(),
                            res.warnings[0]
                        ),
                    )
                };
                *status_message = Some((summary, false));
            }

            if let Some(ref mut bp) = batch_progress
                && was_pending
            {
                if res.sync_error.is_some() && bp.is_sync {
                    bp.failed_tasks += 1;
                } else {
                    bp.completed_tasks += 1;
                }
            }

            if let Some(t) = tasks.iter_mut().find(|t| t.id == task_id) {
                t.progress = 1.0;
                t.status = if res.synced_to_device {
                    TaskStatus::Completed
                } else if let Some(ref sync_err) = res.sync_error {
                    TaskStatus::SyncFailed(format_task_error("Sync", sync_err))
                } else {
                    TaskStatus::ConvertedLocalOnly
                };
            }

            if res.synced_to_device {
                let local_name = res
                    .output_path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string();
                let dev_path = res.synced_device_path.clone().unwrap_or_else(|| {
                    device
                        .path
                        .as_ref()
                        .map(|p| p.join(&local_name))
                        .unwrap_or_else(|| res.output_path.clone())
                });
                let kfx_name = dev_path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or(local_name);
                let now_ts = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let size_formatted = if res.total_bytes > 0 {
                    format_file_size(res.total_bytes)
                } else {
                    "Synced".into()
                };
                let has_word_wise = res.word_wise_glosses.is_some_and(|g| g > 0)
                    && res.word_wise_error.is_none()
                    && res.sdr_error.is_none();
                let folder_meta = folder_items
                    .iter()
                    .find(|i| i.path == target_path)
                    .map(|i| (i.title.clone(), i.author.clone()));

                if let Some(existing) = device_files.iter_mut().find(|f| f.full_path == dev_path) {
                    existing.name = kfx_name;
                    existing.format = "KFX".into();
                    existing.size_formatted = size_formatted;
                    existing.size_bytes = res.total_bytes;
                    existing.modified = "Just now".into();
                    existing.modified_timestamp = now_ts;
                    existing.has_word_wise = has_word_wise;
                    existing.has_sdr = true;
                    if let Some((item_title, item_author)) = folder_meta {
                        existing.title = item_title;
                        existing.author = item_author;
                    }
                } else {
                    let (item_title, item_author) = folder_meta.unwrap_or_else(|| {
                        (
                            res.output_path
                                .file_stem()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .to_string(),
                            "Unknown".into(),
                        )
                    });
                    device_files.push(KindleFile {
                        name: kfx_name,
                        title: item_title,
                        author: item_author,
                        format: "KFX".into(),
                        size_formatted,
                        size_bytes: res.total_bytes,
                        modified: "Just now".into(),
                        modified_timestamp: now_ts,
                        full_path: dev_path,
                        has_word_wise,
                        has_sdr: true,
                    });
                }
            }

            for item in folder_items.iter_mut().filter(|i| matches_target(i)) {
                item.status = if res.synced_to_device {
                    LocalEpubStatus::OnDevice
                } else {
                    LocalEpubStatus::ConvertedLocal
                };
                item.is_selected = false;
            }
        }
        ConversionOutcome::Failed(err) => {
            let formatted = format_task_error("Conversion", &err);
            if let Some(ref mut bp) = batch_progress
                && was_pending
            {
                bp.failed_tasks += 1;
            }
            if let Some(t) = tasks.iter_mut().find(|t| t.id == task_id) {
                t.progress = 1.0;
                t.status = TaskStatus::Failed(formatted.clone());
            }
            for item in folder_items.iter_mut().filter(|i| matches_target(i)) {
                item.status = LocalEpubStatus::Error(formatted.clone());
                item.is_selected = false;
            }
            *status_message = Some((formatted, true));
        }
        ConversionOutcome::Cancelled => {
            if let Some(ref mut bp) = batch_progress
                && was_pending
            {
                bp.failed_tasks += 1;
            }
            if let Some(t) = tasks.iter_mut().find(|t| t.id == task_id) {
                t.progress = 0.0;
                t.status = TaskStatus::Failed("Batch conversion cancelled".into());
            }
            for item in folder_items.iter_mut().filter(|i| matches_target(i)) {
                if matches!(
                    item.status,
                    LocalEpubStatus::InQueue | LocalEpubStatus::Processing { .. }
                ) {
                    item.status = LocalEpubStatus::Unconverted;
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncomingEpubPath {
    pub path: PathBuf,
    pub canonical_path: PathBuf,
    pub size_str: String,
}

/// Collects `.epub` files (plus precomputed canonical paths and size strings) for an incoming
/// dropped file or folder off the UI thread.
pub fn collect_incoming_epub_paths(path: &Path) -> Vec<IncomingEpubPath> {
    let mut paths = Vec::new();
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        let ft = meta.file_type();
        if !ft.is_symlink() {
            if ft.is_file() {
                if path
                    .extension()
                    .and_then(|s| s.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("epub"))
                {
                    paths.push(path.to_path_buf());
                }
            } else if ft.is_dir() {
                collect_epub_files(path, true, 0, 5, &mut paths, None, None);
                paths.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
            }
        }
    }

    paths
        .into_iter()
        .map(|p| {
            let canonical_path = canonicalize_path_fallback(&p);
            let size_str = std::fs::symlink_metadata(&p)
                .ok()
                .filter(|m| !m.file_type().is_symlink() && m.file_type().is_file())
                .map(|m| format_file_size(m.len()))
                .unwrap_or_else(|| "Unknown".into());
            IncomingEpubPath {
                path: p,
                canonical_path,
                size_str,
            }
        })
        .collect()
}

#[derive(Debug, Clone)]
pub struct ConversionResult {
    pub output_path: PathBuf,
    pub total_bytes: u64,
    pub synced_to_device: bool,
    pub synced_device_path: Option<PathBuf>,
    pub sync_error: Option<String>,
    pub word_wise_glosses: Option<usize>,
    pub word_wise_error: Option<String>,
    pub sdr_error: Option<String>,
    pub warnings: Vec<String>,
}

pub(crate) fn build_conversion_options(
    settings: &ConversionSettings,
    device: &DeviceStatus,
) -> kfx_converter::ConversionOptions {
    let should_deploy = settings.auto_deploy && device.connected;
    let device_root = if should_deploy {
        device.root_path.clone().or_else(|| {
            device
                .path
                .as_ref()
                .and_then(|p| p.parent())
                .filter(|pp| !pp.as_os_str().is_empty())
                .map(Path::to_path_buf)
        })
    } else {
        None
    };

    kfx_converter::ConversionOptions {
        content_type: settings.content_type.clone(),
        word_wise: settings.word_wise,
        word_wise_dict: None,
        auto_deploy: should_deploy,
        device_root,
    }
}

/// Executes the complete EPUB to KFX conversion pipeline, including optional
/// baseline cover optimization, Word Wise sidecar (.kll) generation, and Kindle synchronization.
pub fn convert_epub_file<F>(
    input_path: &PathBuf,
    settings: &ConversionSettings,
    device: &DeviceStatus,
    progress: Option<F>,
) -> Result<ConversionResult, String>
where
    F: Fn(f32, &str) + Send + Sync + 'static,
{
    let options = build_conversion_options(settings, device);

    let report = kfx_converter::ConversionPipeline::run(input_path, None, &options, progress)
        .map_err(|e| e.to_string())?;

    Ok(ConversionResult {
        output_path: report.output_path,
        total_bytes: report.total_bytes,
        synced_to_device: report.synced_to_device,
        synced_device_path: report.synced_device_path,
        sync_error: report.sync_error,
        word_wise_glosses: report.word_wise_glosses,
        word_wise_error: report.word_wise_error,
        sdr_error: report.sdr_error,
        warnings: report.warnings,
    })
}

/// Scans the Kindle documents directory (including author subfolders) to load real files stored on the device.
pub fn load_device_files(device: &DeviceStatus) -> Vec<KindleFile> {
    if let Some(doc_path) = &device.path {
        kfx_converter::KindleSync::scan_device_files(doc_path)
    } else {
        Vec::new()
    }
}

/// Deletes an e-book file and its companion .sdr cache directory from the Kindle device.
/// If `allowed_root` is provided, ensures the deletion stays strictly within that directory.
pub fn delete_device_file(allowed_root: Option<&Path>, file: &KindleFile) -> Result<(), String> {
    kfx_converter::KindleSync::delete_book_file_safe(allowed_root, &file.full_path)
        .map_err(|e| format!("Failed to delete book file: {}", e))
}

pub(crate) fn lock_unpoisoned<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn epub_stem_keys(path: &Path, title: &str) -> (String, String, String) {
    let raw_stem = path.file_stem().unwrap_or_default().to_string_lossy();
    (
        raw_stem.to_lowercase(),
        kfx_converter::KindleSync::sanitize_filename(&raw_stem).to_lowercase(),
        kfx_converter::KindleSync::sanitize_filename(title).to_lowercase(),
    )
}

fn update_scan_progress(
    progress: Option<&std::sync::Arc<std::sync::Mutex<ScanProgressState>>>,
    phase: ScanPhase,
) {
    if let Some(p) = progress {
        lock_unpoisoned(p).phase = phase;
    }
}

/// Recursively collects .epub files within dir up to max_depth.
fn collect_epub_files(
    dir: &std::path::Path,
    recursive: bool,
    depth: usize,
    max_depth: usize,
    out: &mut Vec<PathBuf>,
    progress: Option<&std::sync::Arc<std::sync::Mutex<ScanProgressState>>>,
    cancel: Option<&std::sync::Arc<std::sync::atomic::AtomicBool>>,
) {
    if cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Acquire)) {
        return;
    }

    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            if cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Acquire)) {
                return;
            }
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            let ft = meta.file_type();
            if ft.is_symlink() {
                continue;
            }
            if ft.is_file() {
                if path
                    .extension()
                    .and_then(|s| s.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("epub"))
                {
                    out.push(path);
                    if out.len() == 1 || out.len().is_multiple_of(10) {
                        update_scan_progress(
                            progress,
                            ScanPhase::Discovering {
                                found_files: out.len(),
                            },
                        );
                    }
                }
            } else if recursive && ft.is_dir() && depth < max_depth {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                if !name.starts_with('.') && !name.ends_with(".sdr") {
                    collect_epub_files(
                        &path,
                        recursive,
                        depth + 1,
                        max_depth,
                        out,
                        progress,
                        cancel,
                    );
                }
            }
        }
    }
}

/// Scans a local directory for EPUB files, extracts metadata, and cross-references status with Kindle.
#[cfg(test)]
pub fn scan_local_epub_directory(
    folder: &std::path::Path,
    recursive: bool,
    device: &DeviceStatus,
) -> Vec<LocalEpubItem> {
    scan_local_epub_directory_with_progress(folder, recursive, device, None, None)
}

/// Scans a local directory for EPUB files while reporting progress and honoring cancellation.
pub fn scan_local_epub_directory_with_progress(
    folder: &std::path::Path,
    recursive: bool,
    device: &DeviceStatus,
    progress: Option<&std::sync::Arc<std::sync::Mutex<ScanProgressState>>>,
    cancel: Option<&std::sync::Arc<std::sync::atomic::AtomicBool>>,
) -> Vec<LocalEpubItem> {
    let mut files = Vec::new();
    collect_epub_files(folder, recursive, 0, 5, &mut files, progress, cancel);
    if cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Acquire)) {
        return Vec::new();
    }
    files.sort_by(|a, b| a.file_name().cmp(&b.file_name()));

    let total = files.len();
    update_scan_progress(
        progress,
        ScanPhase::ReadingMetadata {
            processed: 0,
            total,
            current_file: String::new(),
        },
    );

    let device_kfx_stems = if device.connected
        && let Some(ref doc_dir) = device.path
    {
        collect_device_kfx_stems(doc_dir)
    } else {
        std::collections::HashSet::new()
    };

    let mut items = Vec::with_capacity(total);

    for (idx, (id_counter, path)) in (1u64..).zip(files).enumerate() {
        if cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Acquire)) {
            return Vec::new();
        }
        let filename = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        update_scan_progress(
            progress,
            ScanPhase::ReadingMetadata {
                processed: idx,
                total,
                current_file: filename.clone(),
            },
        );
        let meta_res = std::fs::metadata(&path);
        let (file_size_bytes, file_size_str) = match &meta_res {
            Ok(meta) => {
                let bytes = meta.len();
                (bytes, format_file_size(bytes))
            }
            Err(_) => (0, "0 KB".into()),
        };

        let (modified_timestamp, modified_str) = meta_res
            .as_ref()
            .ok()
            .and_then(|m| m.modified().ok())
            .map_or_else(|| (0, "Unknown".into()), format_relative_time);

        let (title, author) = match kfx_converter::EpubReader::read_metadata_from_file(&path) {
            Ok(meta) => {
                let t = if meta.title.trim().is_empty() {
                    path.file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string()
                } else {
                    meta.title
                };
                let a = if meta.creators.is_empty() {
                    "Unknown".to_string()
                } else {
                    meta.creators.join(", ")
                };
                (t, a)
            }
            Err(_) => {
                let t = path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string();
                (t, "Unknown".to_string())
            }
        };

        // Determine status
        let local_kfx_exists = path.with_extension("kfx").exists();
        let on_kindle = !device_kfx_stems.is_empty() && {
            let (raw_stem_lower, sanitized_stem_lower, sanitized_title_lower) =
                epub_stem_keys(&path, &title);
            device_kfx_stems.contains(&raw_stem_lower)
                || device_kfx_stems.contains(&sanitized_stem_lower)
                || device_kfx_stems.contains(&sanitized_title_lower)
        };

        let status = if on_kindle {
            LocalEpubStatus::OnDevice
        } else if local_kfx_exists {
            LocalEpubStatus::ConvertedLocal
        } else {
            LocalEpubStatus::Unconverted
        };

        let canonical_path = canonicalize_path_fallback(&path);
        items.push(LocalEpubItem {
            id: id_counter,
            path,
            canonical_path,
            filename,
            title,
            author,
            file_size_bytes,
            file_size_str,
            modified_timestamp,
            modified_str,
            is_selected: false,
            status,
        });
    }

    items
}

/// Safely unmounts and ejects the connected Kindle device.
pub fn eject_kindle_device(device: &DeviceStatus) -> Result<(), String> {
    let root = match (&device.root_path, &device.path) {
        (Some(r), _) => r.as_path(),
        (None, Some(p)) => p.parent().unwrap_or(p.as_path()),
        _ => return Err("No Kindle device connected.".into()),
    };
    kfx_converter::KindleSync::eject_device(root).map_err(|e| e.to_string())
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
