use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::{BatchQueue, DropJob, KindleStudio};
use crate::state::{
    BatchProgressState, ConversionOutcome, ConversionResult, ConversionSettings, ConversionTask,
    DeviceStatus, EpubSortField, KindleFile, LocalEpubItem, LocalEpubStatus, ScanProgressState,
    SortDirection, StudioTab, TaskOrigin, TaskStatus, apply_conversion_outcome_to_state,
    collect_incoming_epub_paths, convert_epub_file, delete_device_file, detect_kindle_device,
    eject_kindle_device, format_file_size, format_task_error, load_device_files,
    resolve_output_folder_target, scan_local_epub_directory_with_progress,
};
use gpui::*;

const MAX_BATCH_WORKERS: usize = 2;
const MAX_DROP_WORKERS: usize = 4;
const MAX_TOTAL_CONVERSION_WORKERS: usize = 4;
const TAB_REFRESH_COOLDOWN: Duration = Duration::from_secs(3);
pub(super) const MAX_TASK_HISTORY: usize = 200;

#[derive(Debug, Clone, PartialEq)]
pub(super) struct ConversionProgressUpdate {
    pub progress: f32,
    pub stage: String,
}

#[derive(Clone)]
pub(super) struct SharedConversionProgress {
    latest: Arc<Mutex<Option<ConversionProgressUpdate>>>,
    dirty: Arc<AtomicBool>,
    done: Arc<AtomicBool>,
}

impl SharedConversionProgress {
    pub(super) fn new() -> Self {
        Self {
            latest: Arc::new(Mutex::new(None)),
            dirty: Arc::new(AtomicBool::new(false)),
            done: Arc::new(AtomicBool::new(false)),
        }
    }

    pub(super) fn record(&self, pct: f32, stage: &str) {
        let progress = if pct.is_finite() {
            pct.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let mut guard = match self.latest.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        *guard = Some(ConversionProgressUpdate {
            progress,
            stage: stage.to_string(),
        });
        drop(guard);
        self.dirty.store(true, Ordering::Release);
    }

    pub(super) fn take_if_dirty(&self) -> Option<ConversionProgressUpdate> {
        if !self.dirty.swap(false, Ordering::AcqRel) {
            return None;
        }
        let mut guard = match self.latest.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.take()
    }

    pub(super) fn mark_done(&self) {
        self.done.store(true, Ordering::Release);
    }

    pub(super) fn is_done(&self) -> bool {
        self.done.load(Ordering::Acquire)
    }
}

struct ProgressDoneGuard(SharedConversionProgress);

impl Drop for ProgressDoneGuard {
    fn drop(&mut self) {
        self.0.mark_done();
    }
}

struct BatchWorkerGuard {
    entity: WeakEntity<KindleStudio>,
    generation: u64,
    cx: AsyncApp,
    armed: bool,
}

impl BatchWorkerGuard {
    fn new(entity: WeakEntity<KindleStudio>, generation: u64, cx: AsyncApp) -> Self {
        Self {
            entity,
            generation,
            cx,
            armed: true,
        }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for BatchWorkerGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let generation = self.generation;
        let _ = self.entity.update(&mut self.cx, |this, cx| {
            this.finish_batch_worker(generation, cx);
        });
    }
}

struct DropWorkerGuard {
    entity: WeakEntity<KindleStudio>,
    cx: AsyncApp,
    armed: bool,
}

impl DropWorkerGuard {
    fn new(entity: WeakEntity<KindleStudio>, cx: AsyncApp) -> Self {
        Self {
            entity,
            cx,
            armed: true,
        }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for DropWorkerGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let _ = self.entity.update(&mut self.cx, |this, cx| {
            this.finish_drop_worker(cx);
        });
    }
}

struct ActiveTaskGuard {
    entity: WeakEntity<KindleStudio>,
    generation: u64,
    task_id: u64,
    path: PathBuf,
    cx: AsyncApp,
    armed: bool,
}

impl ActiveTaskGuard {
    fn new(
        entity: WeakEntity<KindleStudio>,
        generation: u64,
        task_id: u64,
        path: PathBuf,
        cx: AsyncApp,
    ) -> Self {
        Self {
            entity,
            generation,
            task_id,
            path,
            cx,
            armed: true,
        }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for ActiveTaskGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let generation = self.generation;
        let task_id = self.task_id;
        let path = self.path.clone();
        let _ = self.entity.update(&mut self.cx, |this, cx| {
            this.finish_active_batch_task(
                generation,
                task_id,
                &path,
                ConversionOutcome::Cancelled,
                cx,
            );
        });
    }
}

struct DropJobGuard {
    entity: WeakEntity<KindleStudio>,
    task_id: u64,
    path: PathBuf,
    cx: AsyncApp,
    armed: bool,
}

impl DropJobGuard {
    fn new(entity: WeakEntity<KindleStudio>, task_id: u64, path: PathBuf, cx: AsyncApp) -> Self {
        Self {
            entity,
            task_id,
            path,
            cx,
            armed: true,
        }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for DropJobGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let task_id = self.task_id;
        let path = self.path.clone();
        let _ = self.entity.update(&mut self.cx, |this, cx| {
            this.apply_conversion_outcome(task_id, &path, None, ConversionOutcome::Cancelled);
            cx.notify();
        });
    }
}

struct DeleteGuard {
    entity: WeakEntity<KindleStudio>,
    cx: AsyncApp,
    armed: bool,
}

impl DeleteGuard {
    fn new(entity: WeakEntity<KindleStudio>, cx: AsyncApp) -> Self {
        Self {
            entity,
            cx,
            armed: true,
        }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for DeleteGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let _ = self.entity.update(&mut self.cx, |this, cx| {
            this.delete_in_progress = false;
            cx.notify();
        });
    }
}

enum GuardTarget {
    Live(WeakEntity<KindleStudio>, AsyncApp),
    #[cfg(test)]
    Test(std::rc::Rc<std::cell::RefCell<KindleStudio>>),
}

struct DeviceRefreshGuard {
    target: GuardTarget,
    generation: u64,
    armed: bool,
}

impl DeviceRefreshGuard {
    fn new(entity: WeakEntity<KindleStudio>, cx: AsyncApp, generation: u64) -> Self {
        Self {
            target: GuardTarget::Live(entity, cx),
            generation,
            armed: true,
        }
    }

    #[cfg(test)]
    pub(super) fn new_for_test(
        studio: std::rc::Rc<std::cell::RefCell<KindleStudio>>,
        generation: u64,
    ) -> Self {
        Self {
            target: GuardTarget::Test(studio),
            generation,
            armed: true,
        }
    }

    pub(super) fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for DeviceRefreshGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let generation = self.generation;
        match &mut self.target {
            GuardTarget::Live(entity, cx) => {
                let _ = entity.update(cx, |this, cx| {
                    if this.rollback_refresh_guard(generation) {
                        cx.notify();
                    }
                });
            }
            #[cfg(test)]
            GuardTarget::Test(studio) => {
                studio.borrow_mut().rollback_refresh_guard(generation);
            }
        }
    }
}

struct EjectGuard {
    target: GuardTarget,
    armed: bool,
}

impl EjectGuard {
    fn new(entity: WeakEntity<KindleStudio>, cx: AsyncApp) -> Self {
        Self {
            target: GuardTarget::Live(entity, cx),
            armed: true,
        }
    }

    #[cfg(test)]
    pub(super) fn new_for_test(studio: std::rc::Rc<std::cell::RefCell<KindleStudio>>) -> Self {
        Self {
            target: GuardTarget::Test(studio),
            armed: true,
        }
    }

    pub(super) fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for EjectGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        match &mut self.target {
            GuardTarget::Live(entity, cx) => {
                let _ = entity.update(cx, |this, cx| {
                    this.rollback_eject_guard();
                    cx.notify();
                });
            }
            #[cfg(test)]
            GuardTarget::Test(studio) => {
                studio.borrow_mut().rollback_eject_guard();
            }
        }
    }
}

pub(super) fn should_continue_scan_poll(
    update_ok: bool,
    generation_matches: bool,
    cancel_token: &AtomicBool,
) -> bool {
    if !update_ok || !generation_matches {
        cancel_token.store(true, Ordering::Release);
        false
    } else {
        true
    }
}

/// Resolves the final `ConversionOutcome` for an in-flight batch worker job.
///
/// If the worker already produced `Ok(result)` (having written/synced the KFX artifact),
/// preserve `ConversionOutcome::Finished(result)` even if `batch_cancel_token` was flipped
/// while the job was completing.
pub(super) fn resolve_batch_worker_outcome(
    cancelled: bool,
    res: Result<ConversionResult, String>,
) -> ConversionOutcome {
    match res {
        Ok(r) => ConversionOutcome::Finished(r),
        Err(_) if cancelled => ConversionOutcome::Cancelled,
        Err(err) => ConversionOutcome::Failed(err),
    }
}

pub(super) struct PreparedBatchRun {
    pub run_generation: u64,
    pub run_settings: ConversionSettings,
    pub device: DeviceStatus,
    pub cancel_token: Arc<AtomicBool>,
    pub queue: BatchQueue,
    pub num_workers: usize,
}

const MAX_PENDING_FILE_MANAGER_CHILDREN: usize = 16;
static FILE_MANAGER_CHILDREN: std::sync::Mutex<Vec<std::process::Child>> =
    std::sync::Mutex::new(Vec::new());

pub(super) fn build_file_manager_command(dir: &Path) -> Result<std::process::Command, String> {
    if dir.as_os_str().is_empty() {
        return Err("Refusing to open empty folder path.".to_string());
    }
    let lossy = dir.to_string_lossy();
    if lossy.starts_with('-') {
        return Err("Refusing to open folder path starting with '-'.".to_string());
    }
    if lossy.contains('\0') {
        return Err("Refusing to open folder path containing NUL byte.".to_string());
    }
    if !dir.is_absolute() {
        return Err("Refusing to open non-absolute folder path.".to_string());
    }

    #[cfg(target_os = "macos")]
    let cmd = {
        let mut c = std::process::Command::new("open");
        c.arg("--").arg(dir);
        c
    };
    #[cfg(target_os = "windows")]
    let cmd = {
        let mut c = std::process::Command::new("explorer");
        c.arg(dir);
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(dir);
        c
    };

    Ok(cmd)
}

fn spawn_file_manager(dir: &Path) -> Result<(), String> {
    use std::process::Stdio;

    if !dir.is_absolute() {
        return Err("Refusing to open non-absolute folder path.".to_string());
    }
    let meta = std::fs::symlink_metadata(dir).map_err(|e| {
        format!(
            "Refusing to open non-directory path '{}': {}",
            dir.display(),
            e
        )
    })?;
    if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
        return Err(format!(
            "Refusing to open symlink or non-directory path '{}'.",
            dir.display()
        ));
    }

    let canon = std::fs::canonicalize(dir).map_err(|e| {
        format!(
            "Refusing to open unresolvable folder path '{}': {}",
            dir.display(),
            e
        )
    })?;
    let canon_meta = std::fs::symlink_metadata(&canon).map_err(|e| {
        format!(
            "Refusing to open non-directory path '{}': {}",
            canon.display(),
            e
        )
    })?;
    if canon_meta.file_type().is_symlink() || !canon_meta.file_type().is_dir() {
        return Err(format!(
            "Refusing to open symlink or non-directory path '{}'.",
            canon.display()
        ));
    }

    #[cfg(windows)]
    let launch_dir = crate::state::strip_windows_extended_prefix(canon);
    #[cfg(not(windows))]
    let launch_dir = canon;

    let mut cmd = build_file_manager_command(&launch_dir)?;
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    {
        let mut children = FILE_MANAGER_CHILDREN
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        children.retain_mut(|c| matches!(c.try_wait(), Ok(None)));
        if children.len() >= MAX_PENDING_FILE_MANAGER_CHILDREN {
            return Err("Too many file manager windows already launching.".to_string());
        }
    }

    let child = cmd.spawn().map_err(|e| {
        format!(
            "Failed to open output folder '{}': {}",
            launch_dir.display(),
            e
        )
    })?;

    let mut children = FILE_MANAGER_CHILDREN
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    children.retain_mut(|c| matches!(c.try_wait(), Ok(None)));
    if children.len() < MAX_PENDING_FILE_MANAGER_CHILDREN {
        children.push(child);
    }
    Ok(())
}

impl KindleStudio {
    pub(super) fn is_batch_active(&self) -> bool {
        let uncancelled_token = self
            .batch_cancel_token
            .as_ref()
            .is_some_and(|t| !t.load(Ordering::SeqCst));
        let active_uncancelled_progress =
            self.folder_state.batch_progress.as_ref().is_some_and(|bp| {
                !bp.is_cancelled
                    && (bp.active_tasks > 0
                        || bp.completed_tasks + bp.failed_tasks < bp.total_tasks)
            });
        self.batch_active_workers > 0 || uncancelled_token || active_uncancelled_progress
    }

    fn drop_queue_len(&self) -> usize {
        let guard = match self.drop_queue.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.len()
    }

    fn drop_queue_is_empty(&self) -> bool {
        self.drop_queue_len() == 0
    }

    pub(super) fn has_active_tasks(&self) -> bool {
        self.batch_active_workers > 0
            || self.drop_active_workers > 0
            || !self.drop_queue_is_empty()
            || self.delete_in_progress
            || self.tasks.iter().any(|t| {
                matches!(
                    t.status,
                    TaskStatus::Queued | TaskStatus::Converting | TaskStatus::Syncing
                )
            })
    }

    pub(super) fn push_task_bounded(&mut self, task: ConversionTask) {
        self.tasks.insert(0, task);
        self.trim_task_history();
    }

    /// Retains all active tasks (`Queued`, `Converting`, `Syncing`) and at most
    /// `MAX_TASK_HISTORY` newest completed/failed historical tasks.
    pub(super) fn trim_task_history(&mut self) {
        let mut historical_seen = 0usize;
        self.tasks.retain(|t| {
            if matches!(
                t.status,
                TaskStatus::Queued | TaskStatus::Converting | TaskStatus::Syncing
            ) {
                true
            } else {
                historical_seen += 1;
                historical_seen <= MAX_TASK_HISTORY
            }
        });
    }

    pub(super) fn format_conversion_stage(progress: f32, raw_stage: &str) -> String {
        let lower = raw_stage.to_ascii_lowercase();
        if lower.contains("sync") {
            "Syncing to Kindle".to_string()
        } else if lower.contains("word wise") {
            "Word Wise".to_string()
        } else if lower.contains("cover") {
            "Optimizing Cover".to_string()
        } else if lower.contains("serializing") || lower.contains("kfx") {
            "Packaging KFX".to_string()
        } else if lower.contains("reading") || lower.contains("epub") {
            "Reading EPUB".to_string()
        } else if !raw_stage.trim().is_empty() {
            raw_stage.trim().to_string()
        } else if progress >= 0.9 {
            "Syncing to Kindle".to_string()
        } else {
            "Converting".to_string()
        }
    }

    fn find_folder_item_index(&self, path: &Path, canonical_hint: Option<&Path>) -> Option<usize> {
        self.folder_state
            .items
            .iter()
            .position(|i| i.path == path)
            .or_else(|| {
                canonical_hint.and_then(|norm| {
                    self.folder_state
                        .items
                        .iter()
                        .position(|i| i.canonical_path == norm)
                })
            })
    }

    fn matching_folder_item_indices(
        &self,
        path: &Path,
        canonical_hint: Option<&Path>,
    ) -> Vec<usize> {
        let norm_hint = canonical_hint.filter(|norm| !norm.as_os_str().is_empty());
        self.folder_state
            .items
            .iter()
            .enumerate()
            .filter_map(|(idx, item)| {
                if item.path == path || norm_hint.is_some_and(|norm| item.canonical_path == norm) {
                    Some(idx)
                } else {
                    None
                }
            })
            .collect()
    }

    pub(super) fn apply_conversion_progress(
        &mut self,
        task_id: u64,
        target_path: &Path,
        batch_generation: Option<u64>,
        progress: f32,
        stage: &str,
    ) -> bool {
        let pct = if progress.is_finite() {
            progress.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let pct_u8 = (pct * 100.0).round() as u8;
        let display_stage = Self::format_conversion_stage(pct, stage);
        let mut changed = false;

        if let Some(t) = self.tasks.iter_mut().find(|t| t.id == task_id)
            && matches!(
                t.status,
                TaskStatus::Queued | TaskStatus::Converting | TaskStatus::Syncing
            )
        {
            let next_progress = pct.max(t.progress);
            let is_sync_stage = stage.to_ascii_lowercase().contains("sync");
            let next_status = if pct >= 0.9 && (pct < 1.0 || is_sync_stage) {
                TaskStatus::Syncing
            } else if t.status == TaskStatus::Queued {
                TaskStatus::Converting
            } else {
                t.status.clone()
            };
            if (next_progress - t.progress).abs() > f32::EPSILON || next_status != t.status {
                t.progress = next_progress;
                t.status = next_status;
                changed = true;
            }
        }

        let norm_opt = self
            .active_canonical_by_raw
            .get(target_path)
            .map(PathBuf::as_path);
        let mut items_dirty = false;
        for idx in self.matching_folder_item_indices(target_path, norm_opt) {
            if matches!(
                self.folder_state.items[idx].status,
                LocalEpubStatus::InQueue | LocalEpubStatus::Processing { .. }
            ) {
                let next_pct = match &self.folder_state.items[idx].status {
                    LocalEpubStatus::Processing { progress: prev, .. } => pct_u8.max(*prev),
                    _ => pct_u8,
                };
                let next_item_status = LocalEpubStatus::Processing {
                    stage: display_stage.clone(),
                    progress: next_pct,
                };
                if self.folder_state.items[idx].status != next_item_status {
                    self.folder_state.items[idx].status = next_item_status;
                    items_dirty = true;
                    changed = true;
                }
            }
        }
        if items_dirty {
            self.mark_folder_items_dirty();
        }

        if batch_generation == Some(self.batch_generation)
            && let Some(ref mut bp) = self.folder_state.batch_progress
            && bp.current_stage != display_stage
        {
            bp.current_stage = display_stage;
            changed = true;
        }

        changed
    }

    pub(super) fn apply_conversion_outcome(
        &mut self,
        task_id: u64,
        target_path: &Path,
        batch_generation: Option<u64>,
        outcome: ConversionOutcome,
    ) {
        let effective_folder_path = if !target_path.as_os_str().is_empty() {
            let norm = self
                .active_canonical_by_raw
                .remove(target_path)
                .unwrap_or_else(|| target_path.to_path_buf());
            self.active_conversion_paths.remove(&norm);
            self.find_folder_item_index(target_path, Some(&norm))
                .map(|idx| self.folder_state.items[idx].path.clone())
        } else {
            None
        };
        if let ConversionOutcome::Finished(ref r) = outcome {
            self.last_output_path = Some(r.output_path.clone());
            if r.synced_to_device {
                self.device_refresh_generation = self.device_refresh_generation.wrapping_add(1);
            }
        }
        let bp_opt = match batch_generation {
            Some(batch_gen) if batch_gen == self.batch_generation => {
                self.folder_state.batch_progress.as_mut()
            }
            _ => None,
        };
        apply_conversion_outcome_to_state(
            &mut self.tasks,
            &mut self.folder_state.items,
            bp_opt,
            &mut self.files,
            &self.device,
            &mut self.status_message,
            task_id,
            effective_folder_path.as_deref().unwrap_or(target_path),
            outcome,
        );
        self.trim_task_history();
        self.mark_folder_items_dirty();
        self.mark_files_dirty();
    }

    pub(super) fn apply_device_refresh_result(
        &mut self,
        generation: u64,
        device: DeviceStatus,
        mut files: Vec<KindleFile>,
        clear_status: bool,
    ) -> bool {
        if self.device_refresh_generation != generation {
            return false;
        }
        self.device_refresh_in_flight = false;
        if self.eject_in_progress {
            return false;
        }
        if files.iter().any(|f| f.author == "Unknown") && !self.folder_state.items.is_empty() {
            let mut item_by_key: HashMap<String, usize> =
                HashMap::with_capacity(self.folder_state.items.len() * 3);

            // Tier 1 (highest precedence): raw_stem_lower
            for (idx, item) in self.folder_state.items.iter().enumerate() {
                if item.author == "Unknown" {
                    continue;
                }
                let raw_stem = item.path.file_stem().unwrap_or_default().to_string_lossy();
                let raw_stem_lower = raw_stem.to_lowercase();
                if !raw_stem_lower.is_empty() {
                    item_by_key.entry(raw_stem_lower).or_insert(idx);
                }
            }

            // Tier 2: sanitized_stem_lower
            for (idx, item) in self.folder_state.items.iter().enumerate() {
                if item.author == "Unknown" {
                    continue;
                }
                let raw_stem = item.path.file_stem().unwrap_or_default().to_string_lossy();
                let sanitized_stem_lower =
                    kfx_converter::KindleSync::sanitize_filename(&raw_stem).to_lowercase();
                if !sanitized_stem_lower.is_empty() {
                    item_by_key.entry(sanitized_stem_lower).or_insert(idx);
                }
            }

            // Tier 3: sanitized_title_lower (and unsanitized title fallback for synthetic tests)
            for (idx, item) in self.folder_state.items.iter().enumerate() {
                if item.author == "Unknown" {
                    continue;
                }
                let sanitized_title_lower =
                    kfx_converter::KindleSync::sanitize_filename(&item.title).to_lowercase();
                if !sanitized_title_lower.is_empty() {
                    item_by_key.entry(sanitized_title_lower).or_insert(idx);
                }
                let raw_title_lower = item.title.to_lowercase();
                if !raw_title_lower.is_empty() {
                    item_by_key.entry(raw_title_lower).or_insert(idx);
                }
            }

            for file in &mut files {
                if file.author == "Unknown" {
                    let file_stem_lower = file
                        .full_path
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase();
                    let file_title_lower = file.title.to_lowercase();
                    let matched_idx = (!file_stem_lower.is_empty())
                        .then(|| item_by_key.get(&file_stem_lower).copied())
                        .flatten()
                        .or_else(|| {
                            (!file_title_lower.is_empty())
                                .then(|| item_by_key.get(&file_title_lower).copied())
                                .flatten()
                        });
                    if let Some(idx) = matched_idx {
                        let item = &self.folder_state.items[idx];
                        file.title = item.title.clone();
                        file.author = item.author.clone();
                    }
                }
            }
        }
        if let Some(ref pending_delete) = self.confirm_delete_file
            && !files.iter().any(|f| &f.full_path == pending_delete)
        {
            self.confirm_delete_file = None;
        }
        self.device = device;
        self.files = files;
        self.last_device_refresh_at = Some(Instant::now());
        self.mark_files_dirty();
        if clear_status {
            self.status_message = None;
        }
        true
    }

    pub(super) fn decide_tab_switch_refresh(
        &mut self,
        target_tab: StudioTab,
        now: Instant,
    ) -> bool {
        if self.tab == target_tab {
            return false;
        }
        self.tab = target_tab;
        if self.eject_in_progress || self.device_refresh_in_flight || self.has_active_tasks() {
            return false;
        }
        if self
            .last_device_refresh_at
            .is_some_and(|last| now.saturating_duration_since(last) < TAB_REFRESH_COOLDOWN)
        {
            return false;
        }
        true
    }

    pub(super) fn switch_tab(&mut self, target_tab: StudioTab, cx: &mut Context<Self>) {
        let should_refresh = self.decide_tab_switch_refresh(target_tab, Instant::now());
        cx.notify();
        if should_refresh {
            self.refresh_device_internal(false, cx);
        }
    }

    pub fn refresh_device(&mut self, cx: &mut Context<Self>) {
        self.refresh_device_internal(true, cx);
    }

    pub(super) fn rollback_refresh_guard(&mut self, generation: u64) -> bool {
        if self.active_refresh_generation == Some(generation) {
            self.active_refresh_generation = None;
            self.device_refresh_in_flight = false;
            true
        } else {
            false
        }
    }

    pub(super) fn rollback_eject_guard(&mut self) {
        self.eject_in_progress = false;
        self.device_refresh_generation = self.device_refresh_generation.wrapping_add(1);
    }

    pub(super) fn try_begin_refresh_state(&mut self, clear_status: bool) -> Option<u64> {
        if self.eject_in_progress {
            return None;
        }
        if self.device_refresh_in_flight {
            if clear_status {
                self.pending_manual_refresh = true;
            }
            return None;
        }
        self.device_refresh_generation = self.device_refresh_generation.wrapping_add(1);
        let generation = self.device_refresh_generation;
        self.device_refresh_in_flight = true;
        self.active_refresh_generation = Some(generation);
        Some(generation)
    }

    pub(super) fn refresh_device_internal(&mut self, clear_status: bool, cx: &mut Context<Self>) {
        let Some(generation) = self.try_begin_refresh_state(clear_status) else {
            return;
        };

        cx.spawn(async move |this, cx| {
            let mut refresh_guard = DeviceRefreshGuard::new(this.clone(), cx.clone(), generation);
            let (device, files) = cx
                .background_executor()
                .spawn(async move {
                    let dev = detect_kindle_device();
                    let f = load_device_files(&dev);
                    (dev, f)
                })
                .await;

            refresh_guard.disarm();
            this.update(cx, |this, cx| {
                let was_active_task = this.active_refresh_generation == Some(generation);
                if was_active_task {
                    this.active_refresh_generation = None;
                    this.device_refresh_in_flight = false;
                }
                if this.apply_device_refresh_result(generation, device, files, clear_status) {
                    cx.notify();
                }
                if was_active_task && !this.eject_in_progress && this.pending_manual_refresh {
                    this.pending_manual_refresh = false;
                    this.refresh_device_internal(true, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn try_begin_eject(&mut self) -> Result<DeviceStatus, String> {
        if !self.device.connected {
            return Err("No Kindle device connected to eject.".into());
        }
        if self.eject_in_progress {
            return Err("Kindle eject is already in progress.".into());
        }
        if self.has_active_tasks() {
            return Err(
                "Cannot eject Kindle while conversion, sync, or delete tasks are active.".into(),
            );
        }

        let device = self.device.clone();
        self.eject_in_progress = true;
        self.confirm_delete_file = None;
        self.device_refresh_generation = self.device_refresh_generation.wrapping_add(1);
        self.active_refresh_generation = None;
        self.device_refresh_in_flight = false;
        self.pending_manual_refresh = false;
        self.status_message = Some(("Ejecting Kindle device...".into(), false));
        Ok(device)
    }

    pub fn eject_device(&mut self, cx: &mut Context<Self>) {
        let device = match self.try_begin_eject() {
            Ok(d) => d,
            Err(msg) => {
                self.status_message = Some((msg, true));
                cx.notify();
                return;
            }
        };
        cx.notify();

        cx.spawn(async move |this, cx| {
            let mut eject_guard = EjectGuard::new(this.clone(), cx.clone());
            let res = cx
                .background_executor()
                .spawn(async move { eject_kindle_device(&device) })
                .await;

            eject_guard.disarm();
            this.update(cx, |this, cx| {
                this.eject_in_progress = false;
                this.device_refresh_generation = this.device_refresh_generation.wrapping_add(1);
                match res {
                    Ok(_) => {
                        this.status_message = Some(("Kindle device safely ejected.".into(), false));
                        this.device = DeviceStatus::default();
                        this.files.clear();
                        this.mark_files_dirty();
                        this.confirm_delete_file = None;
                    }
                    Err(err) => {
                        this.status_message = Some((format_task_error("Eject failed", &err), true));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn try_begin_delete_file(
        &mut self,
        full_path: &Path,
    ) -> Result<(KindleFile, PathBuf), (String, bool)> {
        if self.eject_in_progress {
            self.confirm_delete_file = None;
            return Err((
                "Cannot delete book while Kindle eject is in progress.".into(),
                true,
            ));
        }
        if !self.device.connected {
            self.confirm_delete_file = None;
            return Err((
                "Cannot delete book: no Kindle device connected.".into(),
                true,
            ));
        }
        if self.delete_in_progress {
            return Err(("A file deletion is already in progress.".into(), true));
        }

        let Some(pos) = self.files.iter().position(|f| f.full_path == full_path) else {
            self.confirm_delete_file = None;
            return Err((
                "Book is no longer present on device; delete cancelled safely.".into(),
                false,
            ));
        };

        let file = self.files[pos].clone();
        let Some(allowed_root) = self
            .device
            .path
            .clone()
            .or_else(|| self.device.root_path.clone())
        else {
            self.confirm_delete_file = None;
            return Err((
                "Cannot delete file: Kindle storage root is not available.".into(),
                true,
            ));
        };

        self.confirm_delete_file = None;
        self.delete_in_progress = true;
        self.status_message = Some((format!("Deleting '{}'...", file.name), false));
        Ok((file, allowed_root))
    }

    pub(super) fn item_matches_deleted_kfx_stem(
        item: &LocalEpubItem,
        deleted_stem_lower: &str,
        deleted_sanitized_lower: &str,
    ) -> bool {
        let raw_stem = item.path.file_stem().unwrap_or_default().to_string_lossy();
        let raw_stem_lower = raw_stem.to_lowercase();
        let sanitized_stem_lower =
            kfx_converter::KindleSync::sanitize_filename(&raw_stem).to_lowercase();
        let sanitized_title_lower =
            kfx_converter::KindleSync::sanitize_filename(&item.title).to_lowercase();
        raw_stem_lower == deleted_stem_lower
            || sanitized_stem_lower == deleted_stem_lower
            || sanitized_title_lower == deleted_stem_lower
            || sanitized_stem_lower == deleted_sanitized_lower
    }

    pub(super) fn apply_device_delete_success(
        &mut self,
        target_path: &Path,
        display_name: &str,
        new_device: DeviceStatus,
        existing_local_kfx: &HashSet<PathBuf>,
    ) {
        self.device_refresh_generation = self.device_refresh_generation.wrapping_add(1);
        self.files.retain(|f| f.full_path != target_path);
        self.mark_files_dirty();

        if let Some(deleted_stem) = target_path.file_stem().and_then(|s| s.to_str()) {
            let deleted_stem_lower = deleted_stem.to_lowercase();
            let deleted_sanitized_lower =
                kfx_converter::KindleSync::sanitize_filename(deleted_stem).to_lowercase();
            let mut folder_changed = false;
            for item in &mut self.folder_state.items {
                if item.status != LocalEpubStatus::OnDevice {
                    continue;
                }
                if Self::item_matches_deleted_kfx_stem(
                    item,
                    &deleted_stem_lower,
                    &deleted_sanitized_lower,
                ) {
                    item.status = if existing_local_kfx.contains(&item.path.with_extension("kfx")) {
                        LocalEpubStatus::ConvertedLocal
                    } else {
                        LocalEpubStatus::Unconverted
                    };
                    folder_changed = true;
                }
            }
            if folder_changed {
                self.mark_folder_items_dirty();
            }
        }

        self.status_message = Some((format!("'{}' book and cache deleted.", display_name), false));
        if !self.eject_in_progress {
            if !new_device.connected {
                self.files.clear();
                self.mark_files_dirty();
            }
            self.device = new_device;
        }
    }

    pub fn delete_file(&mut self, full_path: &Path, cx: &mut Context<Self>) {
        let (file, allowed_root) = match self.try_begin_delete_file(full_path) {
            Ok(pair) => pair,
            Err((msg, is_err)) => {
                self.status_message = Some((msg, is_err));
                cx.notify();
                return;
            }
        };

        let target_path = file.full_path.clone();
        let display_name = file.name.clone();
        let candidate_kfx_paths: Vec<PathBuf> = target_path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|deleted_stem| {
                let deleted_stem_lower = deleted_stem.to_lowercase();
                let deleted_sanitized_lower =
                    kfx_converter::KindleSync::sanitize_filename(deleted_stem).to_lowercase();
                self.folder_state
                    .items
                    .iter()
                    .filter(|item| {
                        item.status == LocalEpubStatus::OnDevice
                            && Self::item_matches_deleted_kfx_stem(
                                item,
                                &deleted_stem_lower,
                                &deleted_sanitized_lower,
                            )
                    })
                    .map(|item| item.path.with_extension("kfx"))
                    .collect()
            })
            .unwrap_or_default();
        cx.notify();

        cx.spawn(async move |this, cx| {
            let mut delete_guard = DeleteGuard::new(this.clone(), cx.clone());
            let (del_res, new_device, existing_local_kfx) = cx
                .background_executor()
                .spawn(async move {
                    let res = delete_device_file(Some(&allowed_root), &file);
                    let dev = detect_kindle_device();
                    let existing_kfx: HashSet<PathBuf> = if res.is_ok() {
                        candidate_kfx_paths
                            .into_iter()
                            .filter(|kfx_path| kfx_path.exists())
                            .collect()
                    } else {
                        HashSet::new()
                    };
                    (res, dev, existing_kfx)
                })
                .await;

            delete_guard.disarm();
            this.update(cx, |this, cx| {
                this.delete_in_progress = false;
                match del_res {
                    Ok(_) => {
                        this.apply_device_delete_success(
                            &target_path,
                            &display_name,
                            new_device,
                            &existing_local_kfx,
                        );
                    }
                    Err(err) => {
                        this.status_message = Some((format_task_error("Delete", &err), true));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn try_set_selected_folder(&mut self, folder: PathBuf) -> Result<(), String> {
        self.can_start_folder_rescan()?;
        self.folder_state.current_folder = Some(folder);
        Ok(())
    }

    pub fn select_folder(&mut self, cx: &mut Context<Self>) {
        if let Err(msg) = self.can_start_folder_rescan() {
            self.status_message = Some((msg, true));
            cx.notify();
            return;
        }
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Select folder containing EPUB books".into()),
        });

        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await
                && let Some(folder) = paths.into_iter().next()
            {
                this.update(cx, |this, cx| {
                    if let Err(msg) = this.try_set_selected_folder(folder) {
                        this.status_message = Some((msg, true));
                        cx.notify();
                        return;
                    }
                    this.rescan_folder(cx);
                })
                .ok();
            }
        })
        .detach();
    }

    pub fn cancel_folder_scan(&mut self, cx: &mut Context<Self>) {
        if let Some(token) = self.scan_cancel_token.take() {
            token.store(true, Ordering::Release);
        }
        self.folder_state.scan_generation = self.folder_state.scan_generation.wrapping_add(1);
        self.folder_state.is_scanning = false;
        self.folder_state.scan_progress = None;
        cx.notify();
    }

    pub(super) fn has_active_folder_conversions(&self) -> bool {
        self.folder_state.items.iter().any(|i| {
            matches!(
                i.status,
                LocalEpubStatus::InQueue | LocalEpubStatus::Processing { .. }
            )
        })
    }

    pub(super) fn can_start_folder_rescan(&self) -> Result<(), String> {
        if self.is_batch_active() || self.has_active_folder_conversions() {
            return Err("Cannot refresh folder while conversion is in progress.".into());
        }
        Ok(())
    }

    pub(super) fn apply_folder_scan_result(
        &mut self,
        generation: u64,
        items: Vec<LocalEpubItem>,
    ) -> bool {
        if self.folder_state.scan_generation != generation {
            return false;
        }
        self.folder_state.is_scanning = false;
        self.folder_state.scan_progress = None;
        self.scan_cancel_token = None;
        if self.is_batch_active() || self.has_active_folder_conversions() {
            return false;
        }
        self.folder_state.items = items;
        self.mark_folder_items_dirty();
        true
    }

    pub fn rescan_folder(&mut self, cx: &mut Context<Self>) {
        if let Err(msg) = self.can_start_folder_rescan() {
            self.status_message = Some((msg, true));
            cx.notify();
            return;
        }
        let Some(folder) = self.folder_state.current_folder.clone() else {
            return;
        };

        if let Some(prev_token) = self.scan_cancel_token.take() {
            prev_token.store(true, Ordering::Release);
        }

        self.folder_state.scan_generation = self.folder_state.scan_generation.wrapping_add(1);
        let generation = self.folder_state.scan_generation;

        let cancel_token = Arc::new(AtomicBool::new(false));
        self.scan_cancel_token = Some(cancel_token.clone());

        self.folder_state.is_scanning = true;
        self.folder_state.scan_progress = Some(ScanProgressState::discovering());
        cx.notify();

        let recursive = self.folder_state.recursive_scan;
        let device = self.device.clone();

        let shared_progress = Arc::new(Mutex::new(ScanProgressState::discovering()));
        let result_slot: Arc<Mutex<Option<Vec<LocalEpubItem>>>> = Arc::new(Mutex::new(None));
        let done = Arc::new(AtomicBool::new(false));

        let progress_bg = shared_progress.clone();
        let result_bg = result_slot.clone();
        let done_bg = done.clone();
        let cancel_bg = cancel_token.clone();

        cx.background_executor()
            .spawn(async move {
                let items = scan_local_epub_directory_with_progress(
                    &folder,
                    recursive,
                    &device,
                    Some(&progress_bg),
                    Some(&cancel_bg),
                );
                if let Ok(mut guard) = result_bg.lock() {
                    *guard = Some(items);
                }
                done_bg.store(true, Ordering::Release);
            })
            .detach();

        cx.spawn(async move |this, cx| {
            let mut last_snapshot: Option<ScanProgressState> = None;
            while !done.load(Ordering::Acquire) {
                cx.background_executor()
                    .timer(Duration::from_millis(80))
                    .await;

                if cancel_token.load(Ordering::Acquire) {
                    return;
                }

                let snapshot = match shared_progress.lock() {
                    Ok(g) => g.clone(),
                    Err(p) => p.into_inner().clone(),
                };

                let changed = last_snapshot.as_ref() != Some(&snapshot);
                let mut generation_matches = true;
                let update_ok = this
                    .update(cx, |this, cx| {
                        if this.folder_state.scan_generation != generation {
                            generation_matches = false;
                            return;
                        }
                        if changed {
                            this.folder_state.scan_progress = Some(snapshot.clone());
                            cx.notify();
                        }
                    })
                    .is_ok();

                if !should_continue_scan_poll(update_ok, generation_matches, &cancel_token) {
                    return;
                }
                if changed {
                    last_snapshot = Some(snapshot);
                }
            }

            if cancel_token.load(Ordering::Acquire) {
                return;
            }

            let items = match result_slot.lock() {
                Ok(mut g) => g.take().unwrap_or_default(),
                Err(p) => p.into_inner().take().unwrap_or_default(),
            };

            this.update(cx, |this, cx| {
                if this.folder_state.scan_generation != generation {
                    return;
                }
                this.apply_folder_scan_result(generation, items);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn toggle_select_all(&mut self, select: bool, cx: &mut Context<Self>) {
        for item in &mut self.folder_state.items {
            item.is_selected = select;
        }
        self.mark_folder_items_dirty();
        cx.notify();
    }

    pub fn select_unconverted_only(&mut self, cx: &mut Context<Self>) {
        for item in &mut self.folder_state.items {
            item.is_selected = item.status == LocalEpubStatus::Unconverted;
        }
        self.mark_folder_items_dirty();
        cx.notify();
    }

    pub fn toggle_item_selection(&mut self, item_id: u64, cx: &mut Context<Self>) {
        if let Some(item) = self.folder_state.items.iter_mut().find(|i| i.id == item_id) {
            item.is_selected = !item.is_selected;
            self.mark_folder_items_dirty();
        }
        cx.notify();
    }

    pub(super) fn finish_batch_worker(&mut self, generation: u64, cx: &mut Context<Self>) {
        if self.batch_generation == generation {
            self.batch_active_workers = self.batch_active_workers.saturating_sub(1);
            if self.batch_active_workers == 0 {
                self.batch_cancel_token = None;
                self.batch_queue = None;
            }
            self.maybe_wake_drop_workers(cx);
            cx.notify();
        }
    }

    pub(super) fn finish_active_batch_task(
        &mut self,
        generation: u64,
        task_id: u64,
        path: &Path,
        outcome: ConversionOutcome,
        cx: &mut Context<Self>,
    ) {
        if self.batch_generation == generation
            && let Some(ref mut bp) = self.folder_state.batch_progress
        {
            bp.active_tasks = bp.active_tasks.saturating_sub(1);
        }
        self.apply_conversion_outcome(task_id, path, Some(generation), outcome);
        cx.notify();
    }

    pub(super) fn finish_drop_worker(&mut self, cx: &mut Context<Self>) {
        self.drop_active_workers = self.drop_active_workers.saturating_sub(1);
        self.maybe_wake_drop_workers(cx);
        cx.notify();
    }

    pub(super) fn cancel_batch_state(&mut self) {
        if let Some(ref token) = self.batch_cancel_token {
            token.store(true, Ordering::SeqCst);
        }
        let active_gen = self.batch_generation;

        let drained: Vec<(u64, PathBuf)> = if let Some(ref queue) = self.batch_queue {
            let mut guard = match queue.lock() {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };
            guard.drain(..).collect()
        } else {
            Vec::new()
        };

        for (task_id, path_buf) in drained {
            self.apply_conversion_outcome(
                task_id,
                &path_buf,
                Some(active_gen),
                ConversionOutcome::Cancelled,
            );
        }

        let remaining_queued_ids: Vec<u64> = self
            .tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Queued && t.origin == TaskOrigin::Batch(active_gen))
            .map(|t| t.id)
            .collect();
        for task_id in remaining_queued_ids {
            self.apply_conversion_outcome(
                task_id,
                Path::new(""),
                Some(active_gen),
                ConversionOutcome::Cancelled,
            );
        }

        for item in self.folder_state.items.iter_mut() {
            if item.status == LocalEpubStatus::InQueue {
                item.status = LocalEpubStatus::Unconverted;
            }
        }
        self.mark_folder_items_dirty();
        if let Some(ref mut bp) = self.folder_state.batch_progress {
            bp.is_cancelled = true;
            bp.current_stage = "Cancelled remaining queue.".into();
        }
        if self.batch_active_workers == 0 {
            self.batch_cancel_token = None;
            self.batch_queue = None;
        }
        self.status_message = Some(("Batch operation cancelled.".into(), false));
    }

    pub fn cancel_batch_conversion(&mut self, cx: &mut Context<Self>) {
        self.cancel_batch_state();
        cx.notify();
    }

    pub(super) fn try_prepare_batch_run(
        &mut self,
        sync_to_kindle: bool,
    ) -> Result<PreparedBatchRun, String> {
        if self.eject_in_progress {
            return Err("Cannot start batch conversion while Kindle eject is in progress.".into());
        }
        if self.is_batch_active() {
            return Err("A batch conversion is already in progress.".into());
        }
        if self.drop_active_workers > 0 || !self.drop_queue_is_empty() {
            return Err(
                "Cannot start batch conversion while drag-and-drop conversions are active.".into(),
            );
        }
        if sync_to_kindle && !self.device.connected {
            return Err("Cannot transfer to Kindle: no Kindle device connected.".into());
        }

        let selected_items: Vec<(PathBuf, PathBuf, String)> = self
            .folder_state
            .items
            .iter()
            .filter(|i| i.is_selected)
            .map(|i| {
                (
                    i.path.clone(),
                    i.canonical_path.clone(),
                    i.file_size_str.clone(),
                )
            })
            .collect();

        if selected_items.is_empty() {
            return Err("Please select books to convert first.".into());
        }

        let mut accepted_items: Vec<(PathBuf, PathBuf, String)> =
            Vec::with_capacity(selected_items.len());
        let mut skipped_duplicates = 0usize;
        for (path, norm, file_size_str) in selected_items {
            if self.active_conversion_paths.contains(&norm)
                || accepted_items
                    .iter()
                    .any(|(_, existing_norm, _)| existing_norm == &norm)
            {
                skipped_duplicates += 1;
            } else {
                accepted_items.push((path, norm, file_size_str));
            }
        }
        if accepted_items.is_empty() {
            return Err("Selected books are already queued or converting.".into());
        }

        // Signal cancel on any stale prior token before bumping batch generation.
        if let Some(prev_token) = self.batch_cancel_token.take() {
            prev_token.store(true, Ordering::SeqCst);
        }
        self.batch_generation = self.batch_generation.wrapping_add(1);
        let run_generation = self.batch_generation;

        let count = accepted_items.len();
        self.status_message = Some((
            if skipped_duplicates > 0 {
                format!(
                    "Starting bounded conversion of {} books (skipped {} already active)...",
                    count, skipped_duplicates
                )
            } else {
                format!(
                    "Starting bounded conversion of {} books (2 concurrent workers)...",
                    count
                )
            },
            false,
        ));

        let mut run_settings = self.settings.clone();
        run_settings.auto_deploy = sync_to_kindle;

        let cancel_token = Arc::new(AtomicBool::new(false));
        self.batch_cancel_token = Some(cancel_token.clone());

        self.folder_state.batch_progress = Some(BatchProgressState {
            total_tasks: count,
            completed_tasks: 0,
            failed_tasks: 0,
            active_tasks: 0,
            current_filename: String::new(),
            current_stage: if sync_to_kindle {
                "Preparing transfer...".into()
            } else {
                "Preparing conversion...".into()
            },
            is_sync: sync_to_kindle,
            is_cancelled: false,
        });

        let accepted_norms: HashSet<PathBuf> = accepted_items
            .iter()
            .map(|(_, norm, _)| norm.clone())
            .collect();
        for item in self.folder_state.items.iter_mut() {
            if item.is_selected && accepted_norms.contains(&item.canonical_path) {
                item.status = LocalEpubStatus::InQueue;
            }
        }
        self.mark_folder_items_dirty();

        let mut queued_tasks = VecDeque::with_capacity(count);
        for (path, norm, file_size_str) in accepted_items {
            self.active_conversion_paths.insert(norm.clone());
            self.active_canonical_by_raw
                .entry(path.clone())
                .or_insert(norm);
            let filename = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let task_id = self.allocate_task_id();
            queued_tasks.push_back((task_id, path));
            self.push_task_bounded(ConversionTask {
                id: task_id,
                filename,
                file_size_str,
                status: TaskStatus::Queued,
                progress: 0.0,
                word_wise: run_settings.word_wise,
                origin: TaskOrigin::Batch(run_generation),
            });
        }

        let device = self.device.clone();

        // Bounded worker pool: max 2 concurrent batch workers within global 4-worker ceiling
        let queue = Arc::new(Mutex::new(queued_tasks));
        self.batch_queue = Some(queue.clone());
        let available_budget =
            MAX_TOTAL_CONVERSION_WORKERS.saturating_sub(self.drop_active_workers);
        let num_workers = MAX_BATCH_WORKERS.min(available_budget).min(count);
        self.batch_active_workers = num_workers;

        Ok(PreparedBatchRun {
            run_generation,
            run_settings,
            device,
            cancel_token,
            queue,
            num_workers,
        })
    }

    pub fn convert_selected_epubs(&mut self, sync_to_kindle: bool, cx: &mut Context<Self>) {
        let PreparedBatchRun {
            run_generation,
            run_settings,
            device,
            cancel_token,
            queue,
            num_workers,
        } = match self.try_prepare_batch_run(sync_to_kindle) {
            Ok(ok) => ok,
            Err(msg) => {
                self.status_message = Some((msg, true));
                cx.notify();
                return;
            }
        };
        cx.notify();

        for _ in 0..num_workers {
            let q = queue.clone();
            let s_clone = run_settings.clone();
            let d_clone = device.clone();
            let cancel = cancel_token.clone();

            cx.spawn(async move |this, cx| {
                let mut worker_guard =
                    BatchWorkerGuard::new(this.clone(), run_generation, cx.clone());
                loop {
                    if cancel.load(Ordering::SeqCst) {
                        break;
                    }

                    let next = {
                        let mut guard = match q.lock() {
                            Ok(g) => g,
                            Err(poisoned) => poisoned.into_inner(),
                        };
                        guard.pop_front()
                    };

                    let Some((task_id, path_buf)) = next else {
                        break;
                    };

                    let filename = path_buf
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string();

                    let mut should_run = false;
                    if this
                        .update(cx, |this, cx| {
                            if cancel.load(Ordering::SeqCst)
                                || this.batch_generation != run_generation
                            {
                                this.apply_conversion_outcome(
                                    task_id,
                                    &path_buf,
                                    Some(run_generation),
                                    ConversionOutcome::Cancelled,
                                );
                                cx.notify();
                                return;
                            }
                            should_run = true;
                            if let Some(t) = this.tasks.iter_mut().find(|t| t.id == task_id) {
                                t.status = TaskStatus::Converting;
                                t.progress = 0.05;
                            }
                            if let Some(ref mut bp) = this.folder_state.batch_progress {
                                bp.active_tasks += 1;
                                bp.current_filename = filename.clone();
                                bp.current_stage = "Starting...".into();
                            }
                            let norm_opt = this.active_canonical_by_raw.get(&path_buf).cloned();
                            let indices =
                                this.matching_folder_item_indices(&path_buf, norm_opt.as_deref());
                            if !indices.is_empty() {
                                for idx in indices {
                                    this.folder_state.items[idx].status =
                                        LocalEpubStatus::Processing {
                                            stage: "Starting...".into(),
                                            progress: 5,
                                        };
                                }
                                this.mark_folder_items_dirty();
                            }
                            cx.notify();
                        })
                        .is_err()
                    {
                        break;
                    }

                    if !should_run {
                        break;
                    }

                    let mut active_task_guard = ActiveTaskGuard::new(
                        this.clone(),
                        run_generation,
                        task_id,
                        path_buf.clone(),
                        cx.clone(),
                    );

                    let shared_progress = SharedConversionProgress::new();
                    let progress_for_poll = shared_progress.clone();
                    let poll_path = path_buf.clone();
                    let poll_this = this.clone();
                    let progress_poller = cx.spawn(async move |cx| {
                        while !progress_for_poll.is_done() {
                            cx.background_executor()
                                .timer(Duration::from_millis(60))
                                .await;
                            if let Some(update) = progress_for_poll.take_if_dirty()
                                && poll_this
                                    .update(cx, |this, cx| {
                                        if this.apply_conversion_progress(
                                            task_id,
                                            &poll_path,
                                            Some(run_generation),
                                            update.progress,
                                            &update.stage,
                                        ) {
                                            cx.notify();
                                        }
                                    })
                                    .is_err()
                            {
                                break;
                            }
                        }
                    });

                    let target_path = path_buf.clone();
                    let s = s_clone.clone();
                    let d = d_clone.clone();
                    let progress_for_bg = shared_progress.clone();
                    let res = cx
                        .background_executor()
                        .spawn(async move {
                            let _done_guard = ProgressDoneGuard(progress_for_bg.clone());
                            convert_epub_file(
                                &target_path,
                                &s,
                                &d,
                                Some(move |pct: f32, msg: &str| {
                                    progress_for_bg.record(pct, msg);
                                }),
                            )
                        })
                        .await;
                    drop(progress_poller);

                    active_task_guard.disarm();
                    let cancel_check = cancel.clone();
                    if this
                        .update(cx, |this, cx| {
                            let outcome = resolve_batch_worker_outcome(
                                cancel_check.load(Ordering::SeqCst),
                                res,
                            );
                            this.finish_active_batch_task(
                                run_generation,
                                task_id,
                                &path_buf,
                                outcome,
                                cx,
                            );
                        })
                        .is_err()
                    {
                        break;
                    }
                }

                worker_guard.disarm();
                let _ = this.update(cx, |this, cx| {
                    this.finish_batch_worker(run_generation, cx);
                });
            })
            .detach();
        }
    }

    pub(super) fn try_prepare_single_convert(
        &mut self,
        path: &Path,
        canonical_path: Option<&Path>,
        sync_to_kindle: bool,
    ) -> Result<(ConversionSettings, PathBuf, Option<String>), String> {
        if self.eject_in_progress {
            return Err("Cannot convert book while Kindle eject is in progress.".into());
        }
        if sync_to_kindle && !self.device.connected {
            return Err("Cannot transfer to Kindle: no Kindle device connected.".into());
        }
        if self.is_batch_active() {
            return Err("Cannot start single conversion while batch conversion is active.".into());
        }
        let norm = canonical_path
            .map(Path::to_path_buf)
            .or_else(|| {
                self.folder_state
                    .items
                    .iter()
                    .find(|i| i.path == path)
                    .map(|i| i.canonical_path.clone())
            })
            .unwrap_or_else(|| path.to_path_buf());
        if self.active_conversion_paths.contains(&norm)
            || self
                .matching_folder_item_indices(path, Some(&norm))
                .into_iter()
                .any(|idx| {
                    matches!(
                        self.folder_state.items[idx].status,
                        LocalEpubStatus::InQueue | LocalEpubStatus::Processing { .. }
                    )
                })
        {
            return Err("Book conversion is already in progress.".into());
        }

        let size_opt = self
            .find_folder_item_index(path, Some(&norm))
            .map(|idx| self.folder_state.items[idx].file_size_str.clone());

        let mut run_settings = self.settings.clone();
        run_settings.auto_deploy = sync_to_kindle;
        Ok((run_settings, norm, size_opt))
    }

    pub fn convert_single_epub(
        &mut self,
        path: PathBuf,
        canonical_path: PathBuf,
        sync_to_kindle: bool,
        cx: &mut Context<Self>,
    ) {
        let (run_settings, norm, size_opt) =
            match self.try_prepare_single_convert(&path, Some(&canonical_path), sync_to_kindle) {
                Ok(ok) => ok,
                Err(msg) => {
                    self.status_message = Some((msg, true));
                    cx.notify();
                    return;
                }
            };
        self.enqueue_drop_epub_jobs(vec![(path, norm, size_opt)], run_settings, cx);
    }

    pub(super) fn apply_empty_incoming_path_feedback(&mut self, incoming: &Path) -> bool {
        if self.drop_active_workers != 0 || !self.drop_queue_is_empty() || self.is_batch_active() {
            return false;
        }
        let label = incoming
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("item");
        let msg = match std::fs::symlink_metadata(incoming) {
            Ok(meta) if meta.file_type().is_symlink() => {
                format!("Skipped symlinked path '{}'.", label)
            }
            Ok(meta) if meta.file_type().is_dir() => {
                format!("No EPUB files found in folder '{}'.", label)
            }
            _ => format!(
                "Skipped '{}': only .epub files or folders containing .epub files are supported.",
                label
            ),
        };
        self.status_message = Some((msg, false));
        true
    }

    pub fn handle_incoming_path(&mut self, path: &Path, cx: &mut Context<Self>) {
        if self.eject_in_progress {
            self.status_message = Some((
                "Cannot accept EPUBs while Kindle eject is in progress.".into(),
                true,
            ));
            cx.notify();
            return;
        }
        let incoming = path.to_path_buf();
        cx.spawn(async move |this, cx| {
            let discovered = cx
                .background_executor()
                .spawn({
                    let incoming = incoming.clone();
                    async move { collect_incoming_epub_paths(&incoming) }
                })
                .await;

            if discovered.is_empty() {
                this.update(cx, |this, cx| {
                    if this.apply_empty_incoming_path_feedback(&incoming) {
                        cx.notify();
                    }
                })
                .ok();
                return;
            }
            this.update(cx, |this, cx| {
                let jobs = discovered
                    .into_iter()
                    .map(|entry| (entry.path, entry.canonical_path, Some(entry.size_str)))
                    .collect();
                let settings = this.settings.clone();
                this.enqueue_drop_epub_jobs(jobs, settings, cx);
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn enqueue_drop_jobs_state(
        &mut self,
        items: Vec<(PathBuf, PathBuf, Option<String>)>,
        run_settings: ConversionSettings,
    ) -> Result<usize, String> {
        if items.is_empty() {
            return Ok(0);
        }
        if self.eject_in_progress {
            return Err("Cannot start conversion while Kindle eject is in progress.".into());
        }

        let mut prepared = Vec::with_capacity(items.len());
        let mut skipped_duplicates = 0usize;
        let mut folder_dirty = false;
        for (path, norm, size_opt) in items {
            if !self.active_conversion_paths.insert(norm.clone()) {
                skipped_duplicates += 1;
                continue;
            }
            for idx in self.matching_folder_item_indices(&path, Some(&norm)) {
                self.folder_state.items[idx].status = LocalEpubStatus::InQueue;
                folder_dirty = true;
            }
            self.active_canonical_by_raw
                .entry(path.clone())
                .or_insert(norm);
            let filename = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let file_size_str = size_opt.unwrap_or_else(|| "Pending...".into());
            let task_id = self.allocate_task_id();
            self.push_task_bounded(ConversionTask {
                id: task_id,
                filename,
                file_size_str,
                status: TaskStatus::Queued,
                progress: 0.0,
                word_wise: run_settings.word_wise,
                origin: TaskOrigin::Drop,
            });
            prepared.push(DropJob {
                task_id,
                path,
                settings: run_settings.clone(),
            });
        }
        if folder_dirty {
            self.mark_folder_items_dirty();
        }

        if skipped_duplicates > 0 {
            self.status_message = Some((
                if prepared.is_empty() {
                    "Skipped duplicate EPUB already queued or converting.".to_string()
                } else {
                    format!(
                        "Skipped {} duplicate EPUB(s) already in progress.",
                        skipped_duplicates
                    )
                },
                false,
            ));
        }
        if prepared.is_empty() {
            return Ok(0);
        }

        let queue_len = {
            let queue = self.drop_queue.clone();
            let mut guard = match queue.lock() {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };
            guard.extend(prepared);
            guard.len()
        };

        let to_spawn = self.compute_drop_workers_to_spawn(queue_len);
        self.drop_active_workers += to_spawn;
        Ok(to_spawn)
    }

    pub(super) fn compute_drop_workers_to_spawn(&self, queue_len: usize) -> usize {
        if queue_len == 0 {
            return 0;
        }
        let desired_drop = MAX_DROP_WORKERS.min(self.drop_active_workers.saturating_add(queue_len));
        let budget_for_drop =
            MAX_TOTAL_CONVERSION_WORKERS.saturating_sub(self.batch_active_workers);
        let target_workers = desired_drop.min(budget_for_drop);
        target_workers.saturating_sub(self.drop_active_workers)
    }

    pub(super) fn claim_pending_drop_workers_state(&mut self) -> usize {
        let queue_len = self.drop_queue_len();
        let to_spawn = self.compute_drop_workers_to_spawn(queue_len);
        self.drop_active_workers += to_spawn;
        to_spawn
    }

    fn maybe_wake_drop_workers(&mut self, cx: &mut Context<Self>) {
        let to_spawn = self.claim_pending_drop_workers_state();
        if to_spawn > 0 {
            self.spawn_drop_workers(to_spawn, cx);
        }
    }

    fn enqueue_drop_epub_jobs(
        &mut self,
        items: Vec<(PathBuf, PathBuf, Option<String>)>,
        run_settings: ConversionSettings,
        cx: &mut Context<Self>,
    ) {
        let had_items = !items.is_empty();
        let to_spawn = match self.enqueue_drop_jobs_state(items, run_settings) {
            Ok(n) => n,
            Err(msg) => {
                self.status_message = Some((msg, true));
                cx.notify();
                return;
            }
        };
        if had_items {
            cx.notify();
        }
        if to_spawn == 0 {
            return;
        }
        self.spawn_drop_workers(to_spawn, cx);
    }

    pub(super) fn should_apply_drop_detected_device(
        &self,
        detected: &DeviceStatus,
        refresh_gen: u64,
    ) -> bool {
        detected.connected
            && !self.eject_in_progress
            && self.device_refresh_generation == refresh_gen
            && !self.device.connected
    }

    pub(super) fn mark_drop_job_started_state(&mut self, task_id: u64, path: &Path) {
        if let Some(t) = self.tasks.iter_mut().find(|t| t.id == task_id) {
            t.status = TaskStatus::Converting;
            t.progress = 0.05;
        }
        let norm_opt = self.active_canonical_by_raw.get(path).map(PathBuf::as_path);
        let indices = self.matching_folder_item_indices(path, norm_opt);
        if !indices.is_empty() {
            for idx in indices {
                self.folder_state.items[idx].status = LocalEpubStatus::Processing {
                    stage: "Starting...".into(),
                    progress: 5,
                };
            }
            self.mark_folder_items_dirty();
        }
    }

    fn spawn_drop_workers(&mut self, count: usize, cx: &mut Context<Self>) {
        for _ in 0..count {
            let q = self.drop_queue.clone();
            cx.spawn(async move |this, cx| {
                let mut worker_guard = DropWorkerGuard::new(this.clone(), cx.clone());
                loop {
                    let next_job = {
                        let mut guard = match q.lock() {
                            Ok(g) => g,
                            Err(poisoned) => poisoned.into_inner(),
                        };
                        guard.pop_front()
                    };

                    let Some(job) = next_job else {
                        break;
                    };

                    let mut current_device = DeviceStatus::default();
                    let mut refresh_gen = 0u64;
                    if this
                        .update(cx, |this, cx| {
                            current_device = this.device.clone();
                            refresh_gen = this.device_refresh_generation;
                            this.mark_drop_job_started_state(job.task_id, &job.path);
                            cx.notify();
                        })
                        .is_err()
                    {
                        break;
                    }

                    let mut drop_job_guard =
                        DropJobGuard::new(this.clone(), job.task_id, job.path.clone(), cx.clone());

                    let shared_progress = SharedConversionProgress::new();
                    let progress_for_poll = shared_progress.clone();
                    let poll_task_id = job.task_id;
                    let poll_path = job.path.clone();
                    let poll_this = this.clone();
                    let progress_poller = cx.spawn(async move |cx| {
                        while !progress_for_poll.is_done() {
                            cx.background_executor()
                                .timer(Duration::from_millis(60))
                                .await;
                            if let Some(update) = progress_for_poll.take_if_dirty()
                                && poll_this
                                    .update(cx, |this, cx| {
                                        if this.apply_conversion_progress(
                                            poll_task_id,
                                            &poll_path,
                                            None,
                                            update.progress,
                                            &update.stage,
                                        ) {
                                            cx.notify();
                                        }
                                    })
                                    .is_err()
                            {
                                break;
                            }
                        }
                    });

                    let bg_path = job.path.clone();
                    let bg_settings = job.settings.clone();
                    let progress_for_bg = shared_progress.clone();
                    let (size_str_opt, detected_device, res) = cx
                        .background_executor()
                        .spawn(async move {
                            let _done_guard = ProgressDoneGuard(progress_for_bg.clone());
                            let size_opt = std::fs::metadata(&bg_path)
                                .ok()
                                .map(|m| format_file_size(m.len()));
                            let detected = if bg_settings.auto_deploy && !current_device.connected {
                                Some(detect_kindle_device())
                            } else {
                                None
                            };
                            let effective_device = detected.as_ref().unwrap_or(&current_device);
                            let conv_res = convert_epub_file(
                                &bg_path,
                                &bg_settings,
                                effective_device,
                                Some(move |pct: f32, msg: &str| {
                                    progress_for_bg.record(pct, msg);
                                }),
                            );
                            (size_opt, detected, conv_res)
                        })
                        .await;
                    drop(progress_poller);

                    drop_job_guard.disarm();
                    if this
                        .update(cx, |this, cx| {
                            if let Some(size_str) = size_str_opt
                                && let Some(t) = this.tasks.iter_mut().find(|t| t.id == job.task_id)
                                && t.file_size_str == "Pending..."
                            {
                                t.file_size_str = size_str;
                            }
                            let mut needs_device_file_refresh = false;
                            if let Some(dev) = detected_device
                                && this.should_apply_drop_detected_device(&dev, refresh_gen)
                            {
                                this.device = dev;
                                needs_device_file_refresh = true;
                            }
                            let outcome = match res {
                                Ok(r) => ConversionOutcome::Finished(r),
                                Err(err) => ConversionOutcome::Failed(err),
                            };
                            this.apply_conversion_outcome(job.task_id, &job.path, None, outcome);
                            if needs_device_file_refresh {
                                this.refresh_device_internal(false, cx);
                            }
                            cx.notify();
                        })
                        .is_err()
                    {
                        break;
                    }
                }

                worker_guard.disarm();
                let _ = this.update(cx, |this, cx| {
                    this.finish_drop_worker(cx);
                });
            })
            .detach();
        }
    }

    pub fn open_output_folder(&mut self, target: &Path, cx: &mut Context<Self>) {
        let target_buf = target.to_path_buf();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let dir = resolve_output_folder_target(&target_buf)?;
                    spawn_file_manager(&dir)
                })
                .await;

            if let Err(err) = res {
                this.update(cx, |this, cx| {
                    this.status_message = Some((err, true));
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    pub(super) fn apply_sort_column_transition(
        sort_field: &mut EpubSortField,
        sort_direction: &mut SortDirection,
        clicked_field: EpubSortField,
    ) {
        if *sort_field == clicked_field {
            *sort_direction = sort_direction.toggle();
        } else {
            *sort_field = clicked_field;
            *sort_direction = match clicked_field {
                EpubSortField::DateModified | EpubSortField::FileSize => SortDirection::Descending,
                _ => SortDirection::Ascending,
            };
        }
    }

    pub(super) fn handle_sort_column_click(
        &mut self,
        field: EpubSortField,
        cx: &mut Context<Self>,
    ) {
        Self::apply_sort_column_transition(
            &mut self.folder_state.sort_field,
            &mut self.folder_state.sort_direction,
            field,
        );
        cx.notify();
    }

    pub(super) fn handle_explorer_sort_column_click(
        &mut self,
        field: EpubSortField,
        cx: &mut Context<Self>,
    ) {
        Self::apply_sort_column_transition(
            &mut self.explorer_sort_field,
            &mut self.explorer_sort_direction,
            field,
        );
        cx.notify();
    }
}

#[cfg(test)]
#[path = "actions_tests.rs"]
mod tests;
