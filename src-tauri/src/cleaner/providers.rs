// Quanamic — Windows System Cleaner Providers (P0 -> P2)
// Copyright (C) 2026 tmq3007 <tmq3007@gmail.com>
// SPDX-License-Identifier: GPL-3.0-only

use crate::cleaner::models::{
    CategoryExecutionResult, CleanupCandidate, CleanupCategoryId, CleanupProgress,
    CleanupRiskLevel, FileActionOutcome, ScanStatus,
};
use crate::cleaner::safety::{classify_io_error, CleanupSafetyValidator};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Output returned by a provider during scanning.
#[derive(Debug, Clone)]
pub struct ProviderScanOutput {
    pub file_count: u64,
    pub total_bytes: u64,
    pub reclaimable_bytes: u64,
    pub skipped_count: u64,
    pub error_count: u64,
    pub status: ScanStatus,
    pub candidates: Vec<CleanupCandidate>,
}

impl ProviderScanOutput {
    pub fn empty(status: ScanStatus) -> Self {
        Self {
            file_count: 0,
            total_bytes: 0,
            reclaimable_bytes: 0,
            skipped_count: 0,
            error_count: 0,
            status,
            candidates: Vec::new(),
        }
    }
}

/// Extensible contract for every cleanup category.
#[allow(dead_code)]
pub trait CleanupProvider: Send + Sync {
    fn id(&self) -> CleanupCategoryId;
    fn risk_level(&self) -> CleanupRiskLevel;
    fn requires_admin(&self) -> bool;
    fn is_handoff_only(&self) -> bool {
        false
    }
    fn enforce_file_age(&self) -> bool {
        false
    }
    fn approved_roots(&self) -> Vec<PathBuf>;

    fn scan(
        &self,
        validator: &CleanupSafetyValidator,
        is_elevated: bool,
        cancel: &AtomicBool,
        seen_paths: &mut HashSet<u64>,
    ) -> ProviderScanOutput;

    fn clean(
        &self,
        validator: &CleanupSafetyValidator,
        is_elevated: bool,
        excluded_files: &HashSet<PathBuf>,
        cancel: &AtomicBool,
        progress: &mut CleanupProgress,
        on_progress: &mut dyn FnMut(&CleanupProgress),
    ) -> CategoryExecutionResult;
}

/// Returns the default ordered set of all 11 Windows cleanup providers (P0 -> P2).
pub fn default_providers() -> Vec<Box<dyn CleanupProvider>> {
    vec![
        // P0 — Recommended / Basic Cleanup
        Box::new(BrowserCacheProvider::system()),
        Box::new(UserTempProvider::system()),
        Box::new(ThumbnailCacheProvider::system()),
        Box::new(RecycleBinProvider),
        // P1 — System & Advanced Cleanup
        Box::new(DirectXShaderCacheProvider::system()),
        Box::new(SystemTempProvider::system()),
        Box::new(CrashDumpProvider::system()),
        Box::new(WindowsUpdateProvider::system()),
        // P2 — Dev / Restricted Cleanup
        Box::new(DevCachesProvider::system()),
        Box::new(PrefetchProvider::system()),
        Box::new(OldWindowsInstallationProvider::system()),
    ]
}

// ---------------------------------------------------------------------------
// Shared Safe Directory Walk & Delete Helpers
// ---------------------------------------------------------------------------

struct DirWalkConfig<'a> {
    roots: &'a [PathBuf],
    recursive: bool,
    enforce_age: bool,
    filename_prefix_ci: Option<&'a str>,
    /// Max candidates retained for UI preview (0 = unbounded for execution).
    max_preview_candidates: usize,
}

/// Zero-allocation case-insensitive 64-bit FNV-1a path hash (avoids allocating 100,000+ heap `String`s during Deep Clean!).
fn hash_path_ci(path: &Path) -> u64 {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for mut u in path.as_os_str().encode_wide() {
            if (b'A' as u16..=b'Z' as u16).contains(&u) {
                u += 32;
            } else if u == b'/' as u16 {
                u = b'\\' as u16;
            }
            h ^= (u & 0xFF) as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
            h ^= (u >> 8) as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        h
    }
    #[cfg(not(windows))]
    {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in path.to_string_lossy().bytes() {
            let lo = b.to_ascii_lowercase();
            h ^= lo as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        h
    }
}

fn scan_directories_safe(
    cfg: &DirWalkConfig<'_>,
    validator: &CleanupSafetyValidator,
    cancel: &AtomicBool,
    seen_paths: &mut HashSet<u64>,
) -> ProviderScanOutput {
    let mut out = ProviderScanOutput::empty(ScanStatus::Completed);
    let mut stack: Vec<PathBuf> = Vec::new();
    let mut any_root_exists = false;
    let mut had_admin_err = false;

    for root in cfg.roots {
        if cancel.load(Ordering::Relaxed) {
            out.status = ScanStatus::Cancelled;
            return out;
        }
        if !root.exists() {
            continue;
        }
        any_root_exists = true;
        match validator.validate_directory_for_traversal(root, cfg.roots) {
            Ok(()) => stack.push(root.clone()),
            Err(FileActionOutcome::RequiresAdministrator) => {
                had_admin_err = true;
                out.skipped_count += 1;
            }
            Err(_) => {
                out.skipped_count += 1;
            }
        }
    }

    if !any_root_exists {
        out.status = ScanStatus::Unavailable;
        return out;
    }

    while let Some(dir) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            out.status = ScanStatus::Cancelled;
            return out;
        }
        let entries = match fs::read_dir(&dir) {
            Ok(rd) => rd,
            Err(e) => {
                match classify_io_error(&e) {
                    FileActionOutcome::RequiresAdministrator => had_admin_err = true,
                    _ => out.error_count += 1,
                }
                out.skipped_count += 1;
                continue;
            }
        };

        for entry_res in entries {
            if cancel.load(Ordering::Relaxed) {
                out.status = ScanStatus::Cancelled;
                return out;
            }
            let entry = match entry_res {
                Ok(e) => e,
                Err(_) => {
                    out.error_count += 1;
                    continue;
                }
            };
            let path = entry.path();

            // Never follow reparse points / symlinks / NTFS junctions.
            if CleanupSafetyValidator::is_reparse_point(&path) {
                out.skipped_count += 1;
                continue;
            }

            let meta = match fs::symlink_metadata(&path) {
                Ok(m) => m,
                Err(_) => {
                    out.skipped_count += 1;
                    continue;
                }
            };

            if meta.is_dir() {
                if cfg.recursive {
                    if validator
                        .validate_directory_for_traversal(&path, cfg.roots)
                        .is_ok()
                    {
                        stack.push(path);
                    } else {
                        out.skipped_count += 1;
                    }
                }
                continue;
            }

            if !meta.is_file() {
                continue;
            }

            if let Some(prefix) = cfg.filename_prefix_ci {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_ascii_lowercase())
                    .unwrap_or_default();
                if !name.starts_with(prefix) {
                    continue;
                }
            }

            match validator.validate_target(&path, cfg.roots, cfg.enforce_age) {
                Ok(valid_meta) => {
                    if !seen_paths.insert(hash_path_ci(&path)) {
                        continue;
                    }
                    let size = valid_meta.len();
                    out.file_count += 1;
                    out.total_bytes = out.total_bytes.saturating_add(size);
                    out.reclaimable_bytes = out.reclaimable_bytes.saturating_add(size);
                    if cfg.max_preview_candidates == 0 {
                        let file_name = path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        out.candidates.push(CleanupCandidate {
                            path,
                            file_name,
                            size_bytes: size,
                        });
                    } else if out.candidates.len() < cfg.max_preview_candidates {
                        let file_name = path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        out.candidates.push(CleanupCandidate {
                            path,
                            file_name,
                            size_bytes: size,
                        });
                    } else if let Some((min_idx, min_item)) = out
                        .candidates
                        .iter()
                        .enumerate()
                        .min_by_key(|(_, c)| c.size_bytes)
                    {
                        if size > min_item.size_bytes {
                            let file_name = path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default();
                            out.candidates[min_idx] = CleanupCandidate {
                                path,
                                file_name,
                                size_bytes: size,
                            };
                        }
                    }
                }
                Err(FileActionOutcome::Skipped) | Err(FileActionOutcome::Protected) => {
                    out.skipped_count += 1;
                }
                Err(FileActionOutcome::RequiresAdministrator) => {
                    had_admin_err = true;
                    out.skipped_count += 1;
                }
                Err(_) => {
                    out.error_count += 1;
                }
            }
        }
    }

    if out.file_count == 0 && had_admin_err {
        out.status = ScanStatus::RequiresAdministrator;
    }
    if cfg.max_preview_candidates > 0 {
        out.candidates
            .sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes));
    }
    out
}

/// Streaming O(depth)-memory directory cleanup: validates and removes eligible files directly during
/// traversal without buffering hundreds of thousands of `CleanupCandidate` paths in RAM!
fn clean_directories_safe(
    category_id: CleanupCategoryId,
    cfg: &DirWalkConfig<'_>,
    validator: &CleanupSafetyValidator,
    excluded_files: &HashSet<PathBuf>,
    cancel: &AtomicBool,
    progress: &mut CleanupProgress,
    on_progress: &mut dyn FnMut(&CleanupProgress),
) -> CategoryExecutionResult {
    let mut res = CategoryExecutionResult::new(category_id);
    if cancel.load(Ordering::Relaxed) {
        return res;
    }

    progress.active_category = Some(category_id);
    on_progress(progress);

    let mut seen: HashSet<u64> = HashSet::new();
    let mut stack: Vec<PathBuf> = Vec::new();
    let mut visited_dirs: HashSet<PathBuf> = HashSet::new();
    let mut since_report = 0u64;

    for root in cfg.roots {
        if cancel.load(Ordering::Relaxed) {
            return res;
        }
        if !root.exists() {
            continue;
        }
        if validator
            .validate_directory_for_traversal(root, cfg.roots)
            .is_ok()
        {
            stack.push(root.clone());
        }
    }

    while let Some(dir) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };

        for entry_res in entries {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let Ok(entry) = entry_res else {
                continue;
            };
            let path = entry.path();
            if CleanupSafetyValidator::is_reparse_point(&path) {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.is_dir() {
                if cfg.recursive
                    && validator
                        .validate_directory_for_traversal(&path, cfg.roots)
                        .is_ok()
                {
                    visited_dirs.insert(path.clone());
                    stack.push(path);
                }
                continue;
            }
            if !meta.is_file() {
                continue;
            }
            if let Some(prefix) = cfg.filename_prefix_ci {
                let matches_prefix = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_ascii_lowercase().starts_with(prefix))
                    .unwrap_or(false);
                if !matches_prefix {
                    continue;
                }
            }

            let Ok(valid_meta) = validator.validate_target(&path, cfg.roots, cfg.enforce_age) else {
                continue;
            };
            if !seen.insert(hash_path_ci(&path)) {
                continue;
            }

            progress.total_items += 1;
            if excluded_files.contains(&path) {
                res.record_outcome(FileActionOutcome::Skipped, 0);
                progress.processed_items += 1;
                progress.skipped_files += 1;
                continue;
            }

            let actual_size = valid_meta.len();
            let outcome_and_bytes = match fs::remove_file(&path) {
                Ok(()) => {
                    if cfg.recursive {
                        if let Some(p) = path.parent() {
                            visited_dirs.insert(p.to_path_buf());
                        }
                    }
                    (FileActionOutcome::Deleted, actual_size)
                }
                Err(e) => (classify_io_error(&e), 0),
            };

            res.record_outcome(outcome_and_bytes.0, outcome_and_bytes.1);
            progress.processed_items += 1;
            match outcome_and_bytes.0 {
                FileActionOutcome::Deleted => {
                    progress.deleted_files += 1;
                    progress.actual_freed_bytes = progress
                        .actual_freed_bytes
                        .saturating_add(outcome_and_bytes.1);
                }
                FileActionOutcome::Failed => progress.failed_files += 1,
                _ => progress.skipped_files += 1,
            }

            since_report += 1;
            if since_report >= 32 {
                since_report = 0;
                on_progress(progress);
            }
        }
    }

    // Deepest-first pruning of empty subdirectories (never deletes approved root itself).
    if cfg.recursive && !cancel.load(Ordering::Relaxed) && !visited_dirs.is_empty() {
        let mut dirs_sorted: Vec<PathBuf> = visited_dirs.into_iter().collect();
        dirs_sorted.sort_by(|a, b| b.as_os_str().len().cmp(&a.as_os_str().len()));
        for dir in dirs_sorted {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            if validator.validate_target(&dir, cfg.roots, false).is_ok() {
                let _ = fs::remove_dir(&dir);
            }
        }
    }

    on_progress(progress);
    res
}

// ---------------------------------------------------------------------------
// P0 — Basic & Recommended Cleanup Providers
// ---------------------------------------------------------------------------

/// Browser & Electron app caches (Chrome, Edge, Discord) — regenerable caches only (never cookies/profiles).
pub struct BrowserCacheProvider {
    roots: Vec<PathBuf>,
}

impl BrowserCacheProvider {
    pub fn system() -> Self {
        let mut roots = Vec::new();
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let l = PathBuf::from(&local);
            roots.push(l.join(r"Google\Chrome\User Data\Default\Cache\Cache_Data"));
            roots.push(l.join(r"Google\Chrome\User Data\Default\Code Cache"));
            roots.push(l.join(r"Microsoft\Edge\User Data\Default\Cache\Cache_Data"));
            roots.push(l.join(r"Microsoft\Edge\User Data\Default\Code Cache"));
        }
        if let Ok(roaming) = std::env::var("APPDATA") {
            let r = PathBuf::from(&roaming);
            roots.push(r.join(r"discord\Cache\Cache_Data"));
            roots.push(r.join(r"discord\Code Cache"));
        }
        Self { roots }
    }
}

impl CleanupProvider for BrowserCacheProvider {
    fn id(&self) -> CleanupCategoryId {
        CleanupCategoryId::BrowserCache
    }
    fn risk_level(&self) -> CleanupRiskLevel {
        CleanupRiskLevel::Safe
    }
    fn requires_admin(&self) -> bool {
        false
    }
    fn approved_roots(&self) -> Vec<PathBuf> {
        self.roots.clone()
    }
    fn scan(
        &self,
        validator: &CleanupSafetyValidator,
        _is_elevated: bool,
        cancel: &AtomicBool,
        seen_paths: &mut HashSet<u64>,
    ) -> ProviderScanOutput {
        scan_directories_safe(
            &DirWalkConfig {
                roots: &self.roots,
                recursive: true,
                enforce_age: false,
                filename_prefix_ci: None,
                max_preview_candidates: 80,
            },
            validator,
            cancel,
            seen_paths,
        )
    }
    fn clean(
        &self,
        validator: &CleanupSafetyValidator,
        _is_elevated: bool,
        excluded_files: &HashSet<PathBuf>,
        cancel: &AtomicBool,
        progress: &mut CleanupProgress,
        on_progress: &mut dyn FnMut(&CleanupProgress),
    ) -> CategoryExecutionResult {
        clean_directories_safe(
            self.id(),
            &DirWalkConfig {
                roots: &self.roots,
                recursive: true,
                enforce_age: false,
                filename_prefix_ci: None,
                max_preview_candidates: 0,
            },
            validator,
            excluded_files,
            cancel,
            progress,
            on_progress,
        )
    }
}

pub struct UserTempProvider {
    roots: Vec<PathBuf>,
}

impl UserTempProvider {
    pub fn system() -> Self {
        let mut roots = Vec::new();
        if let Ok(p) = std::env::var("TEMP").or_else(|_| std::env::var("TMP")) {
            roots.push(PathBuf::from(p));
        }
        Self { roots }
    }

    #[cfg(test)]
    pub fn with_roots(roots: Vec<PathBuf>) -> Self {
        Self { roots }
    }
}

impl CleanupProvider for UserTempProvider {
    fn id(&self) -> CleanupCategoryId {
        CleanupCategoryId::UserTemp
    }
    fn risk_level(&self) -> CleanupRiskLevel {
        CleanupRiskLevel::Safe
    }
    fn requires_admin(&self) -> bool {
        false
    }
    fn enforce_file_age(&self) -> bool {
        true
    }
    fn approved_roots(&self) -> Vec<PathBuf> {
        self.roots.clone()
    }
    fn scan(
        &self,
        validator: &CleanupSafetyValidator,
        _is_elevated: bool,
        cancel: &AtomicBool,
        seen_paths: &mut HashSet<u64>,
    ) -> ProviderScanOutput {
        scan_directories_safe(
            &DirWalkConfig {
                roots: &self.roots,
                recursive: true,
                enforce_age: true,
                filename_prefix_ci: None,
                max_preview_candidates: 80,
            },
            validator,
            cancel,
            seen_paths,
        )
    }
    fn clean(
        &self,
        validator: &CleanupSafetyValidator,
        _is_elevated: bool,
        excluded_files: &HashSet<PathBuf>,
        cancel: &AtomicBool,
        progress: &mut CleanupProgress,
        on_progress: &mut dyn FnMut(&CleanupProgress),
    ) -> CategoryExecutionResult {
        clean_directories_safe(
            self.id(),
            &DirWalkConfig {
                roots: &self.roots,
                recursive: true,
                enforce_age: true,
                filename_prefix_ci: None,
                max_preview_candidates: 0,
            },
            validator,
            excluded_files,
            cancel,
            progress,
            on_progress,
        )
    }
}

pub struct ThumbnailCacheProvider {
    roots: Vec<PathBuf>,
}

impl ThumbnailCacheProvider {
    pub fn system() -> Self {
        let mut roots = Vec::new();
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            roots.push(
                PathBuf::from(local)
                    .join("Microsoft")
                    .join("Windows")
                    .join("Explorer"),
            );
        }
        Self { roots }
    }

    #[allow(dead_code)]
    #[cfg(test)]
    pub fn with_roots(roots: Vec<PathBuf>) -> Self {
        Self { roots }
    }
}

impl CleanupProvider for ThumbnailCacheProvider {
    fn id(&self) -> CleanupCategoryId {
        CleanupCategoryId::ThumbnailCache
    }
    fn risk_level(&self) -> CleanupRiskLevel {
        CleanupRiskLevel::Safe
    }
    fn requires_admin(&self) -> bool {
        false
    }
    fn approved_roots(&self) -> Vec<PathBuf> {
        self.roots.clone()
    }
    fn scan(
        &self,
        validator: &CleanupSafetyValidator,
        _is_elevated: bool,
        cancel: &AtomicBool,
        seen_paths: &mut HashSet<u64>,
    ) -> ProviderScanOutput {
        scan_directories_safe(
            &DirWalkConfig {
                roots: &self.roots,
                recursive: false,
                enforce_age: false,
                filename_prefix_ci: Some("thumbcache_"),
                max_preview_candidates: 80,
            },
            validator,
            cancel,
            seen_paths,
        )
    }
    fn clean(
        &self,
        validator: &CleanupSafetyValidator,
        _is_elevated: bool,
        excluded_files: &HashSet<PathBuf>,
        cancel: &AtomicBool,
        progress: &mut CleanupProgress,
        on_progress: &mut dyn FnMut(&CleanupProgress),
    ) -> CategoryExecutionResult {
        clean_directories_safe(
            self.id(),
            &DirWalkConfig {
                roots: &self.roots,
                recursive: false,
                enforce_age: false,
                filename_prefix_ci: Some("thumbcache_"),
                max_preview_candidates: 0,
            },
            validator,
            excluded_files,
            cancel,
            progress,
            on_progress,
        )
    }
}

/// Recycle Bin provider using Win32 `SHQueryRecycleBinW` and `SHEmptyRecycleBinW`.
/// Never emptied automatically; requires explicit user selection + confirmation.
pub struct RecycleBinProvider;

impl RecycleBinProvider {
    #[cfg(windows)]
    pub fn query_recycle_bin() -> Result<(u64, u64), i32> {
        use windows::core::PCWSTR;
        use windows::Win32::UI::Shell::{SHQueryRecycleBinW, SHQUERYRBINFO};

        // Note: `SHQUERYRBINFO` uses default C alignment (24 bytes on x64).
        let mut info = SHQUERYRBINFO {
            cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32,
            i64Size: 0,
            i64NumItems: 0,
        };
        let hr = unsafe { SHQueryRecycleBinW(PCWSTR::null(), &mut info) };
        match hr {
            Ok(()) => Ok((info.i64NumItems.max(0) as u64, info.i64Size.max(0) as u64)),
            Err(e) => Err(e.code().0),
        }
    }

    #[cfg(windows)]
    fn empty_recycle_bin() -> Result<(), i32> {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::Shell::{
            SHEmptyRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND,
        };

        let flags = SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND;
        let hr = unsafe { SHEmptyRecycleBinW(HWND::default(), PCWSTR::null(), flags) };
        hr.map_err(|e| e.code().0)
    }
}

impl CleanupProvider for RecycleBinProvider {
    fn id(&self) -> CleanupCategoryId {
        CleanupCategoryId::RecycleBin
    }
    fn risk_level(&self) -> CleanupRiskLevel {
        CleanupRiskLevel::Caution
    }
    fn requires_admin(&self) -> bool {
        false
    }
    fn approved_roots(&self) -> Vec<PathBuf> {
        Vec::new()
    }
    fn scan(
        &self,
        _validator: &CleanupSafetyValidator,
        _is_elevated: bool,
        cancel: &AtomicBool,
        _seen_paths: &mut HashSet<u64>,
    ) -> ProviderScanOutput {
        if cancel.load(Ordering::Relaxed) {
            return ProviderScanOutput::empty(ScanStatus::Cancelled);
        }
        #[cfg(windows)]
        match Self::query_recycle_bin() {
            Ok((items, bytes)) => ProviderScanOutput {
                file_count: items,
                total_bytes: bytes,
                reclaimable_bytes: bytes,
                skipped_count: 0,
                error_count: 0,
                status: ScanStatus::Completed,
                candidates: Vec::new(),
            },
            Err(_) => ProviderScanOutput::empty(ScanStatus::Error),
        }
        #[cfg(not(windows))]
        ProviderScanOutput::empty(ScanStatus::Unavailable)
    }

    fn clean(
        &self,
        _validator: &CleanupSafetyValidator,
        _is_elevated: bool,
        _excluded_files: &HashSet<PathBuf>,
        cancel: &AtomicBool,
        progress: &mut CleanupProgress,
        on_progress: &mut dyn FnMut(&CleanupProgress),
    ) -> CategoryExecutionResult {
        let mut res = CategoryExecutionResult::new(self.id());
        if cancel.load(Ordering::Relaxed) {
            return res;
        }
        progress.active_category = Some(self.id());
        on_progress(progress);

        #[cfg(windows)]
        {
            let (before_items, before_bytes) = Self::query_recycle_bin().unwrap_or((0, 0));
            if before_items == 0 && before_bytes == 0 {
                return res;
            }
            progress.total_items = progress.total_items.saturating_add(before_items.max(1));
            on_progress(progress);

            match Self::empty_recycle_bin() {
                Ok(()) => {
                    let (after_items, after_bytes) = Self::query_recycle_bin().unwrap_or((0, 0));
                    let freed = before_bytes.saturating_sub(after_bytes);
                    let deleted = before_items.saturating_sub(after_items).max(1);
                    res.deleted_files = deleted;
                    res.actual_freed_bytes = freed;
                    progress.deleted_files += deleted;
                    progress.processed_items += deleted;
                    progress.actual_freed_bytes =
                        progress.actual_freed_bytes.saturating_add(freed);
                }
                Err(_) => {
                    res.record_outcome(FileActionOutcome::Failed, 0);
                    progress.failed_files += 1;
                    progress.processed_items += 1;
                }
            }
            on_progress(progress);
        }
        res
    }
}

// ---------------------------------------------------------------------------
// P1 — Advanced Cleanup Providers
// ---------------------------------------------------------------------------

pub struct DirectXShaderCacheProvider {
    roots: Vec<PathBuf>,
}

impl DirectXShaderCacheProvider {
    pub fn system() -> Self {
        let mut roots = Vec::new();
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            roots.push(PathBuf::from(local).join("D3DSCache"));
        }
        Self { roots }
    }
}

impl CleanupProvider for DirectXShaderCacheProvider {
    fn id(&self) -> CleanupCategoryId {
        CleanupCategoryId::DirectXShaderCache
    }
    fn risk_level(&self) -> CleanupRiskLevel {
        CleanupRiskLevel::Caution
    }
    fn requires_admin(&self) -> bool {
        false
    }
    fn approved_roots(&self) -> Vec<PathBuf> {
        self.roots.clone()
    }
    fn scan(
        &self,
        validator: &CleanupSafetyValidator,
        _is_elevated: bool,
        cancel: &AtomicBool,
        seen_paths: &mut HashSet<u64>,
    ) -> ProviderScanOutput {
        scan_directories_safe(
            &DirWalkConfig {
                roots: &self.roots,
                recursive: true,
                enforce_age: false,
                filename_prefix_ci: None,
                max_preview_candidates: 80,
            },
            validator,
            cancel,
            seen_paths,
        )
    }
    fn clean(
        &self,
        validator: &CleanupSafetyValidator,
        _is_elevated: bool,
        excluded_files: &HashSet<PathBuf>,
        cancel: &AtomicBool,
        progress: &mut CleanupProgress,
        on_progress: &mut dyn FnMut(&CleanupProgress),
    ) -> CategoryExecutionResult {
        clean_directories_safe(
            self.id(),
            &DirWalkConfig {
                roots: &self.roots,
                recursive: true,
                enforce_age: false,
                filename_prefix_ci: None,
                max_preview_candidates: 0,
            },
            validator,
            excluded_files,
            cancel,
            progress,
            on_progress,
        )
    }
}

pub struct SystemTempProvider {
    roots: Vec<PathBuf>,
}

impl SystemTempProvider {
    pub fn system() -> Self {
        let mut roots = Vec::new();
        if let Ok(win) = std::env::var("SystemRoot").or_else(|_| std::env::var("WINDIR")) {
            roots.push(PathBuf::from(win).join("Temp"));
        }
        Self { roots }
    }
}

impl CleanupProvider for SystemTempProvider {
    fn id(&self) -> CleanupCategoryId {
        CleanupCategoryId::SystemTemp
    }
    fn risk_level(&self) -> CleanupRiskLevel {
        CleanupRiskLevel::Caution
    }
    fn requires_admin(&self) -> bool {
        true
    }
    fn enforce_file_age(&self) -> bool {
        true
    }
    fn approved_roots(&self) -> Vec<PathBuf> {
        self.roots.clone()
    }
    fn scan(
        &self,
        validator: &CleanupSafetyValidator,
        is_elevated: bool,
        cancel: &AtomicBool,
        seen_paths: &mut HashSet<u64>,
    ) -> ProviderScanOutput {
        let mut out = scan_directories_safe(
            &DirWalkConfig {
                roots: &self.roots,
                recursive: true,
                enforce_age: true,
                filename_prefix_ci: None,
                max_preview_candidates: 80,
            },
            validator,
            cancel,
            seen_paths,
        );
        if !is_elevated && out.file_count == 0 {
            out.status = ScanStatus::RequiresAdministrator;
        }
        out
    }
    fn clean(
        &self,
        validator: &CleanupSafetyValidator,
        is_elevated: bool,
        excluded_files: &HashSet<PathBuf>,
        cancel: &AtomicBool,
        progress: &mut CleanupProgress,
        on_progress: &mut dyn FnMut(&CleanupProgress),
    ) -> CategoryExecutionResult {
        if !is_elevated {
            let mut res = CategoryExecutionResult::new(self.id());
            res.record_outcome(FileActionOutcome::RequiresAdministrator, 0);
            progress.skipped_files += 1;
            on_progress(progress);
            return res;
        }
        clean_directories_safe(
            self.id(),
            &DirWalkConfig {
                roots: &self.roots,
                recursive: true,
                enforce_age: true,
                filename_prefix_ci: None,
                max_preview_candidates: 0,
            },
            validator,
            excluded_files,
            cancel,
            progress,
            on_progress,
        )
    }
}

pub struct CrashDumpProvider {
    roots: Vec<PathBuf>,
}

impl CrashDumpProvider {
    pub fn system() -> Self {
        let mut roots = Vec::new();
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            roots.push(PathBuf::from(local).join("CrashDumps"));
        }
        if let Ok(win) = std::env::var("SystemRoot").or_else(|_| std::env::var("WINDIR")) {
            roots.push(PathBuf::from(win).join("Minidump"));
        }
        Self { roots }
    }
}

impl CleanupProvider for CrashDumpProvider {
    fn id(&self) -> CleanupCategoryId {
        CleanupCategoryId::CrashDumps
    }
    fn risk_level(&self) -> CleanupRiskLevel {
        CleanupRiskLevel::Caution
    }
    fn requires_admin(&self) -> bool {
        false
    }
    fn approved_roots(&self) -> Vec<PathBuf> {
        self.roots.clone()
    }
    fn scan(
        &self,
        validator: &CleanupSafetyValidator,
        _is_elevated: bool,
        cancel: &AtomicBool,
        seen_paths: &mut HashSet<u64>,
    ) -> ProviderScanOutput {
        scan_directories_safe(
            &DirWalkConfig {
                roots: &self.roots,
                recursive: true,
                enforce_age: false,
                filename_prefix_ci: None,
                max_preview_candidates: 80,
            },
            validator,
            cancel,
            seen_paths,
        )
    }
    fn clean(
        &self,
        validator: &CleanupSafetyValidator,
        _is_elevated: bool,
        excluded_files: &HashSet<PathBuf>,
        cancel: &AtomicBool,
        progress: &mut CleanupProgress,
        on_progress: &mut dyn FnMut(&CleanupProgress),
    ) -> CategoryExecutionResult {
        clean_directories_safe(
            self.id(),
            &DirWalkConfig {
                roots: &self.roots,
                recursive: true,
                enforce_age: false,
                filename_prefix_ci: None,
                max_preview_candidates: 0,
            },
            validator,
            excluded_files,
            cancel,
            progress,
            on_progress,
        )
    }
}

/// Windows Update Cleanup: inspect-only + safe handoff to Windows Storage Sense / cleanmgr.
/// Never manually deletes WinSxS or active Windows Update servicing files.
pub struct WindowsUpdateProvider {
    roots: Vec<PathBuf>,
}

impl WindowsUpdateProvider {
    pub fn system() -> Self {
        let mut roots = Vec::new();
        if let Ok(win) = std::env::var("SystemRoot").or_else(|_| std::env::var("WINDIR")) {
            roots.push(
                PathBuf::from(win)
                    .join("SoftwareDistribution")
                    .join("Download"),
            );
        }
        Self { roots }
    }
}

impl CleanupProvider for WindowsUpdateProvider {
    fn id(&self) -> CleanupCategoryId {
        CleanupCategoryId::WindowsUpdate
    }
    fn risk_level(&self) -> CleanupRiskLevel {
        CleanupRiskLevel::Advanced
    }
    fn requires_admin(&self) -> bool {
        true
    }
    fn is_handoff_only(&self) -> bool {
        true
    }
    fn approved_roots(&self) -> Vec<PathBuf> {
        self.roots.clone()
    }
    fn scan(
        &self,
        validator: &CleanupSafetyValidator,
        _is_elevated: bool,
        cancel: &AtomicBool,
        seen_paths: &mut HashSet<u64>,
    ) -> ProviderScanOutput {
        scan_directories_safe(
            &DirWalkConfig {
                roots: &self.roots,
                recursive: true,
                enforce_age: false,
                filename_prefix_ci: None,
                max_preview_candidates: 40,
            },
            validator,
            cancel,
            seen_paths,
        )
    }
    fn clean(
        &self,
        _validator: &CleanupSafetyValidator,
        _is_elevated: bool,
        _excluded_files: &HashSet<PathBuf>,
        _cancel: &AtomicBool,
        progress: &mut CleanupProgress,
        on_progress: &mut dyn FnMut(&CleanupProgress),
    ) -> CategoryExecutionResult {
        // Handoff-only: never manually delete Windows Update servicing directories.
        let mut res = CategoryExecutionResult::new(self.id());
        res.record_outcome(FileActionOutcome::Protected, 0);
        progress.skipped_files += 1;
        on_progress(progress);
        res
    }
}

// ---------------------------------------------------------------------------
// P2 — Dev & Restricted Cleanup Providers
// ---------------------------------------------------------------------------

/// Developer package caches (NuGet http-cache, npm-cache) — opt-in only.
pub struct DevCachesProvider {
    roots: Vec<PathBuf>,
}

impl DevCachesProvider {
    pub fn system() -> Self {
        let mut roots = Vec::new();
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let l = PathBuf::from(&local);
            roots.push(l.join(r"NuGet\v3-cache"));
            roots.push(l.join("npm-cache"));
            roots.push(l.join(r"pip\Cache"));
        }
        Self { roots }
    }
}

impl CleanupProvider for DevCachesProvider {
    fn id(&self) -> CleanupCategoryId {
        CleanupCategoryId::DevCaches
    }
    fn risk_level(&self) -> CleanupRiskLevel {
        CleanupRiskLevel::Caution
    }
    fn requires_admin(&self) -> bool {
        false
    }
    fn approved_roots(&self) -> Vec<PathBuf> {
        self.roots.clone()
    }
    fn scan(
        &self,
        validator: &CleanupSafetyValidator,
        _is_elevated: bool,
        cancel: &AtomicBool,
        seen_paths: &mut HashSet<u64>,
    ) -> ProviderScanOutput {
        scan_directories_safe(
            &DirWalkConfig {
                roots: &self.roots,
                recursive: true,
                enforce_age: false,
                filename_prefix_ci: None,
                max_preview_candidates: 80,
            },
            validator,
            cancel,
            seen_paths,
        )
    }
    fn clean(
        &self,
        validator: &CleanupSafetyValidator,
        _is_elevated: bool,
        excluded_files: &HashSet<PathBuf>,
        cancel: &AtomicBool,
        progress: &mut CleanupProgress,
        on_progress: &mut dyn FnMut(&CleanupProgress),
    ) -> CategoryExecutionResult {
        clean_directories_safe(
            self.id(),
            &DirWalkConfig {
                roots: &self.roots,
                recursive: true,
                enforce_age: false,
                filename_prefix_ci: None,
                max_preview_candidates: 0,
            },
            validator,
            excluded_files,
            cancel,
            progress,
            on_progress,
        )
    }
}

pub struct PrefetchProvider {
    roots: Vec<PathBuf>,
}

impl PrefetchProvider {
    pub fn system() -> Self {
        let mut roots = Vec::new();
        if let Ok(win) = std::env::var("SystemRoot").or_else(|_| std::env::var("WINDIR")) {
            roots.push(PathBuf::from(win).join("Prefetch"));
        }
        Self { roots }
    }
}

impl CleanupProvider for PrefetchProvider {
    fn id(&self) -> CleanupCategoryId {
        CleanupCategoryId::Prefetch
    }
    fn risk_level(&self) -> CleanupRiskLevel {
        CleanupRiskLevel::Advanced
    }
    fn requires_admin(&self) -> bool {
        true
    }
    fn approved_roots(&self) -> Vec<PathBuf> {
        self.roots.clone()
    }
    fn scan(
        &self,
        validator: &CleanupSafetyValidator,
        is_elevated: bool,
        cancel: &AtomicBool,
        seen_paths: &mut HashSet<u64>,
    ) -> ProviderScanOutput {
        let mut out = scan_directories_safe(
            &DirWalkConfig {
                roots: &self.roots,
                recursive: false,
                enforce_age: false,
                filename_prefix_ci: None,
                max_preview_candidates: 80,
            },
            validator,
            cancel,
            seen_paths,
        );
        if !is_elevated && out.file_count == 0 {
            out.status = ScanStatus::RequiresAdministrator;
        }
        out
    }
    fn clean(
        &self,
        validator: &CleanupSafetyValidator,
        is_elevated: bool,
        excluded_files: &HashSet<PathBuf>,
        cancel: &AtomicBool,
        progress: &mut CleanupProgress,
        on_progress: &mut dyn FnMut(&CleanupProgress),
    ) -> CategoryExecutionResult {
        if !is_elevated {
            let mut res = CategoryExecutionResult::new(self.id());
            res.record_outcome(FileActionOutcome::RequiresAdministrator, 0);
            progress.skipped_files += 1;
            on_progress(progress);
            return res;
        }
        clean_directories_safe(
            self.id(),
            &DirWalkConfig {
                roots: &self.roots,
                recursive: false,
                enforce_age: false,
                filename_prefix_ci: None,
                max_preview_candidates: 0,
            },
            validator,
            excluded_files,
            cancel,
            progress,
            on_progress,
        )
    }
}

/// Previous Windows Installation (`Windows.old`): inspection + safe handoff only.
/// Never runs unrestricted recursive deletion.
pub struct OldWindowsInstallationProvider {
    roots: Vec<PathBuf>,
}

impl OldWindowsInstallationProvider {
    pub fn system() -> Self {
        let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_string());
        let root = Path::new(&format!("{}\\", drive)).join("Windows.old");
        Self { roots: vec![root] }
    }
}

impl CleanupProvider for OldWindowsInstallationProvider {
    fn id(&self) -> CleanupCategoryId {
        CleanupCategoryId::OldWindowsInstall
    }
    fn risk_level(&self) -> CleanupRiskLevel {
        CleanupRiskLevel::Advanced
    }
    fn requires_admin(&self) -> bool {
        true
    }
    fn is_handoff_only(&self) -> bool {
        true
    }
    fn approved_roots(&self) -> Vec<PathBuf> {
        self.roots.clone()
    }
    fn scan(
        &self,
        validator: &CleanupSafetyValidator,
        _is_elevated: bool,
        cancel: &AtomicBool,
        seen_paths: &mut HashSet<u64>,
    ) -> ProviderScanOutput {
        scan_directories_safe(
            &DirWalkConfig {
                roots: &self.roots,
                recursive: true,
                enforce_age: false,
                filename_prefix_ci: None,
                max_preview_candidates: 40,
            },
            validator,
            cancel,
            seen_paths,
        )
    }
    fn clean(
        &self,
        _validator: &CleanupSafetyValidator,
        _is_elevated: bool,
        _excluded_files: &HashSet<PathBuf>,
        _cancel: &AtomicBool,
        progress: &mut CleanupProgress,
        on_progress: &mut dyn FnMut(&CleanupProgress),
    ) -> CategoryExecutionResult {
        // Handoff-only: Windows.old must be removed via Windows Storage Sense / cleanmgr.
        let mut res = CategoryExecutionResult::new(self.id());
        res.record_outcome(FileActionOutcome::Protected, 0);
        progress.skipped_files += 1;
        on_progress(progress);
        res
    }
}
