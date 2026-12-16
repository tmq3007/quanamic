// Quanamic — System Cleaner Controller & Module Facade
// Copyright (C) 2026 tmq3007 <tmq3007@gmail.com>
// SPDX-License-Identifier: GPL-3.0-only

pub mod boost;
pub mod executor;
pub mod history;
pub mod models;
pub mod permissions;
pub mod providers;
pub mod safety;
pub mod scanner;

use boost::{
    list_installed_apps, list_startup_apps, list_top_processes, run_system_ram_boost,
    terminate_single_process, toggle_startup_app, trim_single_process,
};
use executor::CleanupExecutor;
use history::CleanupHistoryStore;
use models::{
    unix_timestamp_secs, CleanerPhase, CleanerSnapshot, CleanupCategoryId, CleanupProgress,
    CleanupScanResult,
};
use permissions::{
    get_system_storage_overview, is_process_elevated, open_windows_storage_cleanup,
};
use providers::default_providers;
use safety::CleanupSafetyValidator;
use scanner::CleanupScanner;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(windows)]
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// Zero-idle-overhead controller managing on-demand Scan & Clean worker threads.
pub struct CleanerController {
    hwnd_raw: isize,
    wm_msg: u32,
    busy: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    snapshot: Arc<Mutex<CleanerSnapshot>>,
}

impl CleanerController {
    pub fn new(hwnd_raw: isize, wm_msg: u32) -> Self {
        let providers = default_providers();
        let initial_results: Vec<CleanupScanResult> = providers
            .iter()
            .map(|p| {
                CleanupScanResult::empty(
                    p.id(),
                    p.risk_level(),
                    p.requires_admin(),
                    p.is_handoff_only(),
                )
            })
            .collect();

        let snap = CleanerSnapshot {
            phase: CleanerPhase::Idle,
            is_elevated: is_process_elevated(),
            storage: get_system_storage_overview(),
            scan_results: initial_results,
            has_scanned: false,
            last_scan_unix: 0,
            progress: CleanupProgress::default(),
            last_report: None,
            history: CleanupHistoryStore::default_store().load(),
            boosting: false,
            last_boost: None,
            processes: Vec::new(),
            startups: Vec::new(),
            installed_apps: Vec::new(),
        };

        Self {
            hwnd_raw,
            wm_msg,
            busy: Arc::new(AtomicBool::new(false)),
            cancel: Arc::new(AtomicBool::new(false)),
            snapshot: Arc::new(Mutex::new(snap)),
        }
    }

    pub fn snapshot(&self) -> CleanerSnapshot {
        self.snapshot.lock().unwrap().clone()
    }

    #[allow(dead_code)]
    pub fn is_busy(&self) -> bool {
        self.busy.load(Ordering::Acquire)
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Release);
    }

    pub fn open_windows_handoff(&self) {
        let _ = open_windows_storage_cleanup();
    }

    /// Drops transient UI lists (`processes`, `startups`, `installed_apps`, preview file lists)
    /// when Studio closes so Quanamic stays at ultra-low RAM.
    pub fn release_transient_buffers(&self) {
        if self.busy.load(Ordering::Acquire) {
            return;
        }
        if let Ok(mut s) = self.snapshot.lock() {
            s.processes.clear();
            s.processes.shrink_to_fit();
            s.startups.clear();
            s.startups.shrink_to_fit();
            s.installed_apps.clear();
            s.installed_apps.shrink_to_fit();
            for r in &mut s.scan_results {
                r.files.clear();
                r.files.shrink_to_fit();
            }
        }
    }

    /// Runs on-demand System PC Boost (trims working sets across accessible processes).
    pub fn start_boost(&self) -> bool {
        if self
            .busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return false;
        }
        {
            let mut s = self.snapshot.lock().unwrap();
            s.boosting = true;
        }
        post_ui_wakeup(self.hwnd_raw, self.wm_msg);

        let busy = self.busy.clone();
        let snapshot = self.snapshot.clone();
        let hwnd_raw = self.hwnd_raw;
        let wm_msg = self.wm_msg;

        let spawned = std::thread::Builder::new()
            .name("quanamic-pc-boost".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                let res = run_system_ram_boost();
                let procs = list_top_processes(12);
                if let Ok(mut s) = snapshot.lock() {
                    s.boosting = false;
                    s.last_boost = Some(res);
                    s.processes = procs;
                }
                busy.store(false, Ordering::Release);
                crate::core::perf::trim_process_working_set();
                post_ui_wakeup(hwnd_raw, wm_msg);
            });
        if spawned.is_err() {
            if let Ok(mut s) = self.snapshot.lock() {
                s.boosting = false;
            }
            self.busy.store(false, Ordering::Release);
            post_ui_wakeup(self.hwnd_raw, self.wm_msg);
            return false;
        }
        true
    }

    /// On-demand refresh of top RAM processes (zero polling when idle).
    pub fn refresh_processes(&self) {
        let snapshot = self.snapshot.clone();
        let hwnd_raw = self.hwnd_raw;
        let wm_msg = self.wm_msg;
        let _ = std::thread::Builder::new()
            .name("quanamic-procs".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                let procs = list_top_processes(12);
                if let Ok(mut s) = snapshot.lock() {
                    s.processes = procs;
                }
                post_ui_wakeup(hwnd_raw, wm_msg);
            });
    }

    /// Trims working-set RAM of one process and refreshes the process list.
    pub fn trim_process(&self, pid: u32) {
        let snapshot = self.snapshot.clone();
        let hwnd_raw = self.hwnd_raw;
        let wm_msg = self.wm_msg;
        let _ = std::thread::Builder::new()
            .name("quanamic-trim-pid".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                let _ = trim_single_process(pid);
                let procs = list_top_processes(12);
                if let Ok(mut s) = snapshot.lock() {
                    s.processes = procs;
                }
                post_ui_wakeup(hwnd_raw, wm_msg);
            });
    }

    pub fn end_process(&self, pid: u32, name: String) {
        let snapshot = self.snapshot.clone();
        let hwnd_raw = self.hwnd_raw;
        let wm_msg = self.wm_msg;
        let _ = std::thread::Builder::new()
            .name("quanamic-end-pid".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                let _ = terminate_single_process(pid, &name);
                std::thread::sleep(std::time::Duration::from_millis(120));
                let procs = list_top_processes(12);
                if let Ok(mut s) = snapshot.lock() {
                    s.processes = procs;
                }
                post_ui_wakeup(hwnd_raw, wm_msg);
            });
    }

    /// On-demand refresh of HKCU Startup applications.
    pub fn refresh_startups(&self) {
        let snapshot = self.snapshot.clone();
        let hwnd_raw = self.hwnd_raw;
        let wm_msg = self.wm_msg;
        let _ = std::thread::Builder::new()
            .name("quanamic-startup".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                let list = list_startup_apps();
                if let Ok(mut s) = snapshot.lock() {
                    s.startups = list;
                }
                post_ui_wakeup(hwnd_raw, wm_msg);
            });
    }

    /// Safely enables or disables an HKCU Startup application.
    pub fn toggle_startup(&self, name: String, enable: bool) {
        let snapshot = self.snapshot.clone();
        let hwnd_raw = self.hwnd_raw;
        let wm_msg = self.wm_msg;
        let _ = std::thread::Builder::new()
            .name("quanamic-startup-tog".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                let _ = toggle_startup_app(&name, enable);
                let list = list_startup_apps();
                if let Ok(mut s) = snapshot.lock() {
                    s.startups = list;
                }
                post_ui_wakeup(hwnd_raw, wm_msg);
            });
    }

    /// On-demand discovery of installed Windows applications from Start Menu shortcuts.
    pub fn refresh_installed_apps(&self) {
        let snapshot = self.snapshot.clone();
        let hwnd_raw = self.hwnd_raw;
        let wm_msg = self.wm_msg;
        let _ = std::thread::Builder::new()
            .name("quanamic-apps-scan".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                let apps = list_installed_apps();
                if let Ok(mut s) = snapshot.lock() {
                    s.installed_apps = apps;
                }
                post_ui_wakeup(hwnd_raw, wm_msg);
            });
    }

    /// Starts an asynchronous, cancellable scan across all providers.
    /// Prevents overlapping scans via an atomic single-flight guard.
    pub fn start_scan(&self, temp_min_age_hours: u32) -> bool {
        if self
            .busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return false;
        }

        self.cancel.store(false, Ordering::Release);
        {
            let mut s = self.snapshot.lock().unwrap();
            s.phase = CleanerPhase::Scanning;
            s.progress = CleanupProgress {
                active_category: Some(CleanupCategoryId::UserTemp),
                processed_items: 0,
                total_items: CleanupCategoryId::ALL.len() as u64,
                ..Default::default()
            };
        }
        post_ui_wakeup(self.hwnd_raw, self.wm_msg);

        let busy = self.busy.clone();
        let cancel = self.cancel.clone();
        let snapshot = self.snapshot.clone();
        let hwnd_raw = self.hwnd_raw;
        let wm_msg = self.wm_msg;

        let spawned = std::thread::Builder::new()
            .name("quanamic-cleaner-scan".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                let elevated = is_process_elevated();
                let storage = get_system_storage_overview();
                let validator = CleanupSafetyValidator::for_system(temp_min_age_hours);
                let providers = default_providers();
                let mut last_post = Instant::now();

                let results = CleanupScanner::scan_all(
                    &providers,
                    &validator,
                    elevated,
                    &cancel,
                    &mut |prog, partial| {
                        if last_post.elapsed() >= Duration::from_millis(80) {
                            last_post = Instant::now();
                            if let Ok(mut s) = snapshot.lock() {
                                s.progress = prog.clone();
                                if !partial.is_empty() {
                                    for p in partial {
                                        if let Some(slot) = s
                                            .scan_results
                                            .iter_mut()
                                            .find(|r| r.category_id == p.category_id)
                                        {
                                            *slot = p.clone();
                                        }
                                    }
                                }
                            }
                            post_ui_wakeup(hwnd_raw, wm_msg);
                        }
                    },
                );

                if let Ok(mut s) = snapshot.lock() {
                    s.phase = CleanerPhase::Idle;
                    s.is_elevated = elevated;
                    s.storage = storage;
                    s.scan_results = results;
                    s.has_scanned = true;
                    s.last_scan_unix = unix_timestamp_secs();
                    s.progress = CleanupProgress::default();
                }
                busy.store(false, Ordering::Release);
                crate::core::perf::trim_process_working_set();
                post_ui_wakeup(hwnd_raw, wm_msg);
            });

        if spawned.is_err() {
            if let Ok(mut s) = self.snapshot.lock() {
                s.phase = CleanerPhase::Idle;
            }
            self.busy.store(false, Ordering::Release);
            post_ui_wakeup(self.hwnd_raw, self.wm_msg);
            return false;
        }
        true
    }

    /// Starts an asynchronous, cancellable cleanup of the user-confirmed categories.
    pub fn start_clean(
        &self,
        selected: Vec<CleanupCategoryId>,
        excluded_files: HashSet<PathBuf>,
        temp_min_age_hours: u32,
    ) -> bool {
        if selected.is_empty() {
            return false;
        }
        if self
            .busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return false;
        }

        self.cancel.store(false, Ordering::Release);
        {
            let mut s = self.snapshot.lock().unwrap();
            s.phase = CleanerPhase::Cleaning;
            s.last_report = None;
            s.progress = CleanupProgress {
                active_category: selected.first().copied(),
                ..Default::default()
            };
        }
        post_ui_wakeup(self.hwnd_raw, self.wm_msg);

        let busy = self.busy.clone();
        let cancel = self.cancel.clone();
        let snapshot = self.snapshot.clone();
        let hwnd_raw = self.hwnd_raw;
        let wm_msg = self.wm_msg;

        let spawned = std::thread::Builder::new()
            .name("quanamic-cleaner-exec".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                let elevated = is_process_elevated();
                let validator = CleanupSafetyValidator::for_system(temp_min_age_hours);
                let providers = default_providers();
                let history_store = CleanupHistoryStore::default_store();
                let mut last_post = Instant::now();

                let report = CleanupExecutor::execute(
                    &providers,
                    &selected,
                    &excluded_files,
                    &validator,
                    elevated,
                    &cancel,
                    Some(&history_store),
                    &mut |prog| {
                        if last_post.elapsed() >= Duration::from_millis(80) {
                            last_post = Instant::now();
                            if let Ok(mut s) = snapshot.lock() {
                                s.progress = prog.clone();
                            }
                            post_ui_wakeup(hwnd_raw, wm_msg);
                        }
                    },
                );

                // Rescan only the cleaned categories so remaining locked files show accurately.
                let mut seen = std::collections::HashSet::new();
                let mut refreshed: Vec<CleanupScanResult> = Vec::new();
                let no_cancel = AtomicBool::new(false);
                for p in &providers {
                    if selected.contains(&p.id()) && !p.is_handoff_only() {
                        let out = p.scan(&validator, elevated, &no_cancel, &mut seen);
                        refreshed.push(CleanupScanResult {
                            category_id: p.id(),
                            file_count: out.file_count,
                            total_bytes: out.total_bytes,
                            reclaimable_bytes: out.reclaimable_bytes,
                            risk_level: p.risk_level(),
                            status: out.status,
                            skipped_count: out.skipped_count,
                            error_count: out.error_count,
                            requires_admin: p.requires_admin(),
                            handoff_only: p.is_handoff_only(),
                            scanned_at_unix: unix_timestamp_secs(),
                            files: out.candidates,
                        });
                    }
                }

                let storage = get_system_storage_overview();
                let history = history_store.load();

                if let Ok(mut s) = snapshot.lock() {
                    s.phase = CleanerPhase::Idle;
                    s.storage = storage;
                    for upd in refreshed {
                        if let Some(slot) = s
                            .scan_results
                            .iter_mut()
                            .find(|r| r.category_id == upd.category_id)
                        {
                            *slot = upd;
                        }
                    }
                    s.last_report = Some(report);
                    s.history = history;
                    s.progress = CleanupProgress::default();
                }
                busy.store(false, Ordering::Release);
                crate::core::perf::trim_process_working_set();
                post_ui_wakeup(hwnd_raw, wm_msg);
            });

        if spawned.is_err() {
            if let Ok(mut s) = self.snapshot.lock() {
                s.phase = CleanerPhase::Idle;
            }
            self.busy.store(false, Ordering::Release);
            post_ui_wakeup(self.hwnd_raw, self.wm_msg);
            return false;
        }
        true
    }
}

fn post_ui_wakeup(hwnd_raw: isize, wm_msg: u32) {
    #[cfg(windows)]
    if hwnd_raw != 0 {
        unsafe {
            let _ = PostMessageW(
                HWND(hwnd_raw as *mut core::ffi::c_void),
                wm_msg,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}

// ===========================================================================
// Unit, Integration & Security Tests (Isolated Temp Directories Only!)
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cleaner::models::{
        CleanupRiskLevel, ExecutionStatus, FileActionOutcome, ScanStatus,
    };
    use crate::cleaner::providers::{CleanupProvider, ThumbnailCacheProvider, UserTempProvider};
    use std::fs::{self, File};
    use std::io::Write;
    use std::path::PathBuf;
    use std::sync::atomic::AtomicU64;

    static TEST_SEQ: AtomicU64 = AtomicU64::new(1);

    struct TestSandbox {
        root: PathBuf,
    }

    impl TestSandbox {
        fn new(label: &str) -> Self {
            let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "quanamic_cleaner_test_{}_{}_{}",
                label,
                std::process::id(),
                seq
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("create sandbox dir");
            Self { root: dir }
        }

        fn path(&self) -> &PathBuf {
            &self.root
        }
    }

    impl Drop for TestSandbox {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn write_bytes(path: &PathBuf, bytes: &[u8]) {
        if let Some(p) = path.parent() {
            fs::create_dir_all(p).unwrap();
        }
        let mut f = File::create(path).unwrap();
        f.write_all(bytes).unwrap();
    }

    #[test]
    fn unit_path_traversal_and_device_paths_rejected() {
        let sb = TestSandbox::new("traversal");
        let approved = vec![sb.path().clone()];
        let validator = CleanupSafetyValidator::with_protected_roots(vec![], Duration::ZERO);

        let evil_parent = sb.path().join("..").join("escape.txt");
        assert_eq!(
            validator.validate_target(&evil_parent, &approved, false).unwrap_err(),
            FileActionOutcome::Protected
        );
        assert!(CleanupSafetyValidator::has_unsafe_path_syntax(
            std::path::Path::new(r"\\.\PhysicalDrive0")
        ));
        assert!(CleanupSafetyValidator::has_unsafe_path_syntax(
            std::path::Path::new(r"\\?\GLOBALROOT\Device\Harddisk0")
        ));
    }

    #[test]
    fn unit_protected_paths_and_prefix_bypass_blocked() {
        let sb = TestSandbox::new("protected");
        let approved_dir = sb.path().join("temp");
        let sibling_dir = sb.path().join("temp2");
        let protected_sub = approved_dir.join(".net");
        fs::create_dir_all(&approved_dir).unwrap();
        fs::create_dir_all(&sibling_dir).unwrap();
        fs::create_dir_all(&protected_sub).unwrap();

        let ok_file = approved_dir.join("junk.tmp");
        let sibling_file = sibling_dir.join("not_approved.tmp");
        let protected_file = protected_sub.join("runtime.dll");
        write_bytes(&ok_file, b"12345");
        write_bytes(&sibling_file, b"99999");
        write_bytes(&protected_file, b"abc");

        let validator = CleanupSafetyValidator::with_protected_roots(
            vec![protected_sub.clone()],
            Duration::ZERO,
        );
        let approved = vec![approved_dir.clone()];

        assert!(validator.validate_target(&ok_file, &approved, false).is_ok());
        // Sibling `temp2` must NEVER match `temp`
        assert_eq!(
            validator.validate_target(&sibling_file, &approved, false).unwrap_err(),
            FileActionOutcome::Protected
        );
        // Protected `.net` subfolder inside approved root must be blocked
        assert_eq!(
            validator.validate_target(&protected_file, &approved, false).unwrap_err(),
            FileActionOutcome::Protected
        );
        // Root directory itself must never be eligible for deletion
        assert_eq!(
            validator.validate_target(&approved_dir, &approved, false).unwrap_err(),
            FileActionOutcome::Protected
        );
    }

    #[test]
    fn unit_file_age_protection_skips_fresh_temp_files() {
        let sb = TestSandbox::new("age");
        let f = sb.path().join("fresh.tmp");
        write_bytes(&f, b"hello");

        let validator = CleanupSafetyValidator::with_protected_roots(
            vec![],
            Duration::from_secs(24 * 3600),
        );
        let approved = vec![sb.path().clone()];
        assert_eq!(
            validator.validate_target(&f, &approved, true).unwrap_err(),
            FileActionOutcome::Skipped
        );
        // When enforce_age = false, same file is eligible
        assert!(validator.validate_target(&f, &approved, false).is_ok());
    }

    #[test]
    fn integration_scan_deduplicates_overlapping_roots_and_cleans_accurately() {
        let sb = TestSandbox::new("scan_clean");
        let f1 = sb.path().join("a.tmp");
        let f2 = sb.path().join("sub").join("b.tmp");
        write_bytes(&f1, &[1u8; 100]);
        write_bytes(&f2, &[2u8; 250]);

        let validator = CleanupSafetyValidator::with_protected_roots(vec![], Duration::ZERO);
        let providers: Vec<Box<dyn CleanupProvider>> = vec![
            Box::new(UserTempProvider::with_roots(vec![sb.path().clone()])),
            // Duplicate overlapping provider pointing at same folder
            Box::new(UserTempProvider::with_roots(vec![sb.path().clone()])),
        ];
        let cancel = AtomicBool::new(false);
        let scan = CleanupScanner::scan_all(&providers, &validator, false, &cancel, &mut |_, _| {});

        // First provider counts both files (350 bytes); second sees 0 due to cross-provider dedup
        assert_eq!(scan[0].file_count, 2);
        assert_eq!(scan[0].total_bytes, 350);
        assert_eq!(scan[1].file_count, 0);
        assert_eq!(scan[1].total_bytes, 0);

        // Execute cleanup on UserTemp with isolated history store outside cleaned root
        let exec_providers: Vec<Box<dyn CleanupProvider>> = vec![Box::new(
            UserTempProvider::with_roots(vec![sb.path().clone()]),
        )];
        let hist_sb = TestSandbox::new("hist");
        let hist_store = CleanupHistoryStore::with_path(hist_sb.path().join("history.json"));

        let res = CleanupExecutor::execute(
            &exec_providers,
            &[CleanupCategoryId::UserTemp],
            &HashSet::new(),
            &validator,
            false,
            &cancel,
            Some(&hist_store),
            &mut |_| {},
        );
        assert_eq!(res.deleted_files, 2);
        assert_eq!(res.failed_files, 0);
        assert_eq!(res.actual_freed_bytes, 350);
        assert_eq!(res.status, ExecutionStatus::Completed);
        assert!(!f1.exists());
        assert!(!f2.exists());
        // Empty subdirectory `sub` should also be pruned, while root remains
        assert!(!sb.path().join("sub").exists());
        assert!(sb.path().exists());

        // History persisted cleanly without personal file paths
        let records = hist_store.load();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].deleted_files, 2);
        assert_eq!(records[0].actual_freed_bytes, 350);
        let raw_json = fs::read_to_string(hist_sb.path().join("history.json")).unwrap();
        assert!(!raw_json.contains("a.tmp"));
        assert!(!raw_json.contains("b.tmp"));
    }

    #[test]
    fn integration_locked_file_classified_as_in_use_not_crash() {
        let sb = TestSandbox::new("locked");
        let locked_path = sb.path().join("thumbcache_96.db");
        let free_path = sb.path().join("thumbcache_32.db");
        let other_file = sb.path().join("keep_me.dat");
        write_bytes(&locked_path, &[7u8; 512]);
        write_bytes(&free_path, &[8u8; 128]);
        write_bytes(&other_file, &[9u8; 64]);

        // Hold an exclusive lock on `locked_path` (Windows share_mode = 0)
        #[cfg(windows)]
        let _lock_guard = {
            use std::os::windows::fs::OpenOptionsExt;
            fs::OpenOptions::new()
                .read(true)
                .write(true)
                .share_mode(0)
                .open(&locked_path)
                .unwrap()
        };

        let validator = CleanupSafetyValidator::with_protected_roots(vec![], Duration::ZERO);
        let providers: Vec<Box<dyn CleanupProvider>> = vec![Box::new(
            ThumbnailCacheProvider::with_roots(vec![sb.path().clone()]),
        )];
        let cancel = AtomicBool::new(false);
        let res = CleanupExecutor::execute(
            &providers,
            &[CleanupCategoryId::ThumbnailCache],
            &HashSet::new(),
            &validator,
            false,
            &cancel,
            None,
            &mut |_| {},
        );

        assert_eq!(res.deleted_files, 1);
        assert_eq!(res.actual_freed_bytes, 128);
        assert_eq!(res.category_results[0].in_use_files, 1);
        assert_eq!(res.status, ExecutionStatus::CompletedWithWarnings);
        assert!(!free_path.exists());
        assert!(locked_path.exists());
        // Non-thumbcache file untouched
        assert!(other_file.exists());
    }

    #[test]
    fn integration_cancellation_stops_scan_and_clean() {
        let sb = TestSandbox::new("cancel");
        write_bytes(&sb.path().join("x.tmp"), &[1u8; 64]);

        let validator = CleanupSafetyValidator::with_protected_roots(vec![], Duration::ZERO);
        let providers: Vec<Box<dyn CleanupProvider>> = vec![Box::new(
            UserTempProvider::with_roots(vec![sb.path().clone()]),
        )];
        let cancel = AtomicBool::new(true);

        let scan = CleanupScanner::scan_all(&providers, &validator, false, &cancel, &mut |_, _| {});
        assert_eq!(scan[0].status, ScanStatus::Cancelled);

        let exec = CleanupExecutor::execute(
            &providers,
            &[CleanupCategoryId::UserTemp],
            &HashSet::new(),
            &validator,
            false,
            &cancel,
            None,
            &mut |_| {},
        );
        assert_eq!(exec.status, ExecutionStatus::Cancelled);
        assert_eq!(exec.deleted_files, 0);
        assert!(sb.path().join("x.tmp").exists());
    }

    #[cfg(windows)]
    #[test]
    fn security_ntfs_junction_not_followed_or_deleted() {
        let sb = TestSandbox::new("junction");
        let temp_dir = sb.path().join("temp");
        let victim_dir = sb.path().join("victim_docs");
        fs::create_dir_all(&temp_dir).unwrap();
        fs::create_dir_all(&victim_dir).unwrap();
        let victim_file = victim_dir.join("important.txt");
        write_bytes(&victim_file, b"DO NOT DELETE");

        // Create an NTFS directory junction inside `temp` pointing to `victim_docs`
        let junction_path = temp_dir.join("evil_link");
        let status = std::process::Command::new("cmd")
            .args([
                "/C",
                "mklink",
                "/J",
                &junction_path.to_string_lossy(),
                &victim_dir.to_string_lossy(),
            ])
            .output()
            .expect("invoke mklink /J");
        assert!(status.status.success(), "mklink /J failed: {:?}", status);

        let validator = CleanupSafetyValidator::with_protected_roots(vec![], Duration::ZERO);
        let providers: Vec<Box<dyn CleanupProvider>> =
            vec![Box::new(UserTempProvider::with_roots(vec![temp_dir.clone()]))];
        let cancel = AtomicBool::new(false);

        let scan = CleanupScanner::scan_all(&providers, &validator, false, &cancel, &mut |_, _| {});
        assert_eq!(scan[0].file_count, 0, "junction target must not be scanned");

        let exec = CleanupExecutor::execute(
            &providers,
            &[CleanupCategoryId::UserTemp],
            &HashSet::new(),
            &validator,
            false,
            &cancel,
            None,
            &mut |_| {},
        );
        assert_eq!(exec.deleted_files, 0);
        assert!(victim_file.exists(), "victim file outside root MUST survive");
    }

    #[test]
    fn integration_per_file_exclusion_preserves_unchecked_file() {
        let sb = TestSandbox::new("exclude_file");
        let keep_file = sb.path().join("keep_me.tmp");
        let del_file = sb.path().join("delete_me.tmp");
        write_bytes(&keep_file, &[1u8; 64]);
        write_bytes(&del_file, &[2u8; 128]);

        let validator = CleanupSafetyValidator::with_protected_roots(vec![], Duration::ZERO);
        let providers: Vec<Box<dyn CleanupProvider>> = vec![Box::new(
            UserTempProvider::with_roots(vec![sb.path().clone()]),
        )];
        let cancel = AtomicBool::new(false);
        let mut excluded = HashSet::new();
        excluded.insert(keep_file.clone());

        let res = CleanupExecutor::execute(
            &providers,
            &[CleanupCategoryId::UserTemp],
            &excluded,
            &validator,
            false,
            &cancel,
            None,
            &mut |_| {},
        );
        assert_eq!(res.deleted_files, 1);
        assert_eq!(res.skipped_files, 1);
        assert_eq!(res.actual_freed_bytes, 128);
        assert!(keep_file.exists(), "user-unchecked file MUST be preserved");
        assert!(!del_file.exists());
    }

    #[test]
    fn unit_risk_classification_and_handoff_invariants() {
        let providers = default_providers();
        assert_eq!(providers.len(), 11);
        for p in &providers {
            match p.id() {
                CleanupCategoryId::BrowserCache
                | CleanupCategoryId::UserTemp
                | CleanupCategoryId::ThumbnailCache => {
                    assert_eq!(p.risk_level(), CleanupRiskLevel::Safe);
                    assert!(!p.is_handoff_only());
                }
                CleanupCategoryId::RecycleBin
                | CleanupCategoryId::DirectXShaderCache
                | CleanupCategoryId::SystemTemp
                | CleanupCategoryId::CrashDumps
                | CleanupCategoryId::DevCaches => {
                    assert_eq!(p.risk_level(), CleanupRiskLevel::Caution);
                }
                CleanupCategoryId::WindowsUpdate | CleanupCategoryId::OldWindowsInstall => {
                    assert_eq!(p.risk_level(), CleanupRiskLevel::Advanced);
                    assert!(p.is_handoff_only(), "OS servicing/Windows.old must be handoff-only");
                }
                CleanupCategoryId::Prefetch => {
                    assert_eq!(p.risk_level(), CleanupRiskLevel::Advanced);
                    assert!(p.requires_admin());
                }
            }
        }
    }
}
