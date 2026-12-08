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

    if !dir.is_dir() {
        return Err(format!(
            "Refusing to open non-directory path '{}'.",
            dir.display()
        ));
    }
    let mut cmd = build_file_manager_command(dir)?;
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to open output folder '{}': {}", dir.display(), e))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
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
        if let Some(idx) = self.find_folder_item_index(target_path, norm_opt)
            && matches!(
                self.folder_state.items[idx].status,
                LocalEpubStatus::InQueue | LocalEpubStatus::Processing { .. }
            )
        {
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
                self.mark_folder_items_dirty();
                changed = true;
            }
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
            let (device, files) = cx
                .background_executor()
                .spawn(async move {
                    let dev = detect_kindle_device();
                    let f = load_device_files(&dev);
                    (dev, f)
                })
                .await;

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
            let res = cx
                .background_executor()
                .spawn(async move { eject_kindle_device(&device) })
                .await;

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
                            if let Some(item) = this
                                .folder_state
                                .items
                                .iter_mut()
                                .find(|i| i.path == path_buf)
                            {
                                item.status = LocalEpubStatus::Processing {
                                    stage: "Starting...".into(),
                                    progress: 5,
                                };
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
                .find_folder_item_index(path, Some(&norm))
                .is_some_and(|idx| {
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
                .spawn(async move { collect_incoming_epub_paths(&incoming) })
                .await;

            if discovered.is_empty() {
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

    #[allow(dead_code)]
    pub fn process_epub_file(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.handle_incoming_path(path, cx);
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
            if let Some(idx) = self.find_folder_item_index(&path, Some(&norm)) {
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
        if let Some(idx) = self.find_folder_item_index(path, norm_opt) {
            self.folder_state.items[idx].status = LocalEpubStatus::Processing {
                stage: "Starting...".into(),
                progress: 5,
            };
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
mod tests {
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

        KindleStudio::apply_sort_column_transition(
            &mut field,
            &mut dir,
            EpubSortField::DateModified,
        );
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
        let within_cooldown =
            stamped + TAB_REFRESH_COOLDOWN.saturating_sub(Duration::from_millis(1));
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

        // Reject empty, flag-prefixed, and NUL-containing paths directly
        assert!(build_file_manager_command(Path::new("")).is_err());
        assert!(build_file_manager_command(Path::new("-rf")).is_err());
        assert!(build_file_manager_command(Path::new("--help")).is_err());
        assert!(build_file_manager_command(Path::new("/tmp/a\0b")).is_err());

        // Verify platform binary and argv slice for a valid directory path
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

        // Verify spawn_file_manager rejects non-existent path without spawning any process
        let tmp = tempfile::tempdir().expect("tempdir");
        let missing = tmp.path().join("nonexistent_output_dir");
        let err = spawn_file_manager(&missing).expect_err("Non-existent path must be rejected");
        assert!(err.contains("non-directory"));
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
            studio.apply_conversion_outcome(
                link_task_id,
                &link_a,
                None,
                ConversionOutcome::Cancelled,
            );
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
        assert!(studio.apply_conversion_progress(
            link_task_id,
            &symlink_path,
            None,
            0.42,
            "Packaging"
        ));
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
}
