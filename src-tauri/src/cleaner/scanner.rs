// Quanamic — System Cleaner Scanning Engine
// Copyright (C) 2026 tmq3007 <tmq3007@gmail.com>
// SPDX-License-Identifier: GPL-3.0-only

use crate::cleaner::models::{
    unix_timestamp_secs, CleanupProgress, CleanupScanResult, ScanStatus,
};
use crate::cleaner::providers::CleanupProvider;
use crate::cleaner::safety::CleanupSafetyValidator;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};

/// Scans all registered cleanup providers sequentially with shared duplicate-path detection,
/// cooperative cancellation, and progress reporting.
pub struct CleanupScanner;

impl CleanupScanner {
    pub fn scan_all(
        providers: &[Box<dyn CleanupProvider>],
        validator: &CleanupSafetyValidator,
        is_elevated: bool,
        cancel: &AtomicBool,
        on_progress: &mut dyn FnMut(&CleanupProgress, &[CleanupScanResult]),
    ) -> Vec<CleanupScanResult> {
        let mut results: Vec<CleanupScanResult> = Vec::with_capacity(providers.len());
        let mut seen_paths: HashSet<String> = HashSet::new();
        let mut progress = CleanupProgress {
            active_category: None,
            processed_items: 0,
            total_items: providers.len() as u64,
            deleted_files: 0,
            skipped_files: 0,
            failed_files: 0,
            actual_freed_bytes: 0,
        };

        for provider in providers {
            if cancel.load(Ordering::Relaxed) {
                results.push(CleanupScanResult {
                    category_id: provider.id(),
                    file_count: 0,
                    total_bytes: 0,
                    reclaimable_bytes: 0,
                    risk_level: provider.risk_level(),
                    status: ScanStatus::Cancelled,
                    skipped_count: 0,
                    error_count: 0,
                    requires_admin: provider.requires_admin(),
                    handoff_only: provider.is_handoff_only(),
                    scanned_at_unix: unix_timestamp_secs(),
                    files: Vec::new(),
                });
                continue;
            }

            progress.active_category = Some(provider.id());
            on_progress(&progress, &results);

            let out = provider.scan(validator, is_elevated, cancel, &mut seen_paths);
            let item = CleanupScanResult {
                category_id: provider.id(),
                file_count: out.file_count,
                total_bytes: out.total_bytes,
                reclaimable_bytes: out.reclaimable_bytes,
                risk_level: provider.risk_level(),
                status: out.status,
                skipped_count: out.skipped_count,
                error_count: out.error_count,
                requires_admin: provider.requires_admin(),
                handoff_only: provider.is_handoff_only(),
                scanned_at_unix: unix_timestamp_secs(),
                files: out.candidates,
            };
            results.push(item);

            progress.processed_items += 1;
            on_progress(&progress, &results);
        }

        results
    }
}
