// Quanamic — System Cleaner Execution Engine
// Copyright (C) 2026 tmq3007 <tmq3007@gmail.com>
// SPDX-License-Identifier: GPL-3.0-only

use crate::cleaner::history::CleanupHistoryStore;
use crate::cleaner::models::{
    unix_timestamp_secs, CategoryExecutionResult, CleanupCategoryId, CleanupExecutionResult,
    CleanupHistoryRecord, CleanupProgress, ExecutionStatus,
};
use crate::cleaner::providers::CleanupProvider;
use crate::cleaner::safety::CleanupSafetyValidator;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

/// Executes user-confirmed cleanup selections with file-level error isolation,
/// cooperative cancellation, actual freed-byte accounting, and history persistence.
pub struct CleanupExecutor;

impl CleanupExecutor {
    pub fn execute(
        providers: &[Box<dyn CleanupProvider>],
        selected: &[CleanupCategoryId],
        excluded_files: &HashSet<PathBuf>,
        validator: &CleanupSafetyValidator,
        is_elevated: bool,
        cancel: &AtomicBool,
        history_store: Option<&CleanupHistoryStore>,
        on_progress: &mut dyn FnMut(&CleanupProgress),
    ) -> CleanupExecutionResult {
        let started_at_unix = unix_timestamp_secs();
        let operation_id = format!("OP-{}", started_at_unix);
        let selected_set: HashSet<CleanupCategoryId> = selected.iter().copied().collect();

        let mut progress = CleanupProgress::default();
        let mut category_results: Vec<CategoryExecutionResult> = Vec::new();
        let mut executed_categories: Vec<CleanupCategoryId> = Vec::new();

        for provider in providers {
            if !selected_set.contains(&provider.id()) {
                continue;
            }
            // Never auto-delete handoff-only categories even if accidentally included.
            if provider.is_handoff_only() {
                continue;
            }
            if cancel.load(Ordering::Relaxed) {
                break;
            }

            executed_categories.push(provider.id());
            let cat_res = provider.clean(
                validator,
                is_elevated,
                excluded_files,
                cancel,
                &mut progress,
                on_progress,
            );
            category_results.push(cat_res);
        }

        let ended_at_unix = unix_timestamp_secs();
        let mut deleted_files = 0u64;
        let mut skipped_files = 0u64;
        let mut failed_files = 0u64;
        let mut actual_freed_bytes = 0u64;

        for r in &category_results {
            deleted_files = deleted_files.saturating_add(r.deleted_files);
            skipped_files = skipped_files.saturating_add(r.skipped_files);
            failed_files = failed_files.saturating_add(r.failed_files);
            actual_freed_bytes = actual_freed_bytes.saturating_add(r.actual_freed_bytes);
        }

        let status = if cancel.load(Ordering::Relaxed) {
            ExecutionStatus::Cancelled
        } else if failed_files > 0 && deleted_files == 0 {
            ExecutionStatus::Failed
        } else if failed_files > 0 || skipped_files > 0 {
            ExecutionStatus::CompletedWithWarnings
        } else {
            ExecutionStatus::Completed
        };

        let result = CleanupExecutionResult {
            operation_id,
            started_at_unix,
            ended_at_unix,
            selected_categories: executed_categories,
            category_results,
            deleted_files,
            skipped_files,
            failed_files,
            actual_freed_bytes,
            status,
        };

        if let Some(store) = history_store {
            if !result.selected_categories.is_empty() {
                let _ = store.append(CleanupHistoryRecord::from(&result));
            }
        }

        result
    }
}
