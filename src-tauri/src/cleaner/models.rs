// Quanamic — System Cleaner Data Models
// Copyright (C) 2026 tmq3007 <tmq3007@gmail.com>
// SPDX-License-Identifier: GPL-3.0-only

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// All supported Windows System Cleaner categories ordered by priority (P0 -> P2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CleanupCategoryId {
    // P0 — Basic & Recommended Cleanup
    BrowserCache,
    UserTemp,
    ThumbnailCache,
    RecycleBin,
    // P1 — Advanced Cleanup
    DirectXShaderCache,
    SystemTemp,
    CrashDumps,
    WindowsUpdate,
    // P2 — Advanced / Dev / Restricted Cleanup
    DevCaches,
    Prefetch,
    OldWindowsInstall,
}

impl CleanupCategoryId {
    pub const ALL: [CleanupCategoryId; 11] = [
        Self::BrowserCache,
        Self::UserTemp,
        Self::ThumbnailCache,
        Self::RecycleBin,
        Self::DirectXShaderCache,
        Self::SystemTemp,
        Self::CrashDumps,
        Self::WindowsUpdate,
        Self::DevCaches,
        Self::Prefetch,
        Self::OldWindowsInstall,
    ];
}

/// Risk classification driving UI badges and default selection policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CleanupRiskLevel {
    Safe,
    Caution,
    Advanced,
}

/// Per-file / per-operation outcome. No silent failures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FileActionOutcome {
    Deleted,
    Skipped,
    Failed,
    AlreadyMissing,
    RequiresAdministrator,
    Protected,
    InUse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScanStatus {
    Idle,
    Completed,
    Cancelled,
    RequiresAdministrator,
    Unavailable,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExecutionStatus {
    Completed,
    CompletedWithWarnings,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanerPhase {
    Idle,
    Scanning,
    Cleaning,
}

/// System drive storage metrics (via `GetDiskFreeSpaceExW`).
#[derive(Debug, Clone, Copy, Default)]
pub struct StorageOverview {
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub used_bytes: u64,
}

impl StorageOverview {
    pub fn used_ratio(&self) -> f32 {
        if self.total_bytes == 0 {
            0.0
        } else {
            (self.used_bytes as f64 / self.total_bytes as f64).clamp(0.0, 1.0) as f32
        }
    }
}

/// A single scanned file candidate held transiently in memory (never persisted to history).
#[derive(Debug, Clone)]
pub struct CleanupCandidate {
    pub path: PathBuf,
    pub file_name: String,
    pub size_bytes: u64,
}

/// Result of scanning a single cleanup category.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct CleanupScanResult {
    pub category_id: CleanupCategoryId,
    pub file_count: u64,
    pub total_bytes: u64,
    pub reclaimable_bytes: u64,
    pub risk_level: CleanupRiskLevel,
    pub status: ScanStatus,
    pub skipped_count: u64,
    pub error_count: u64,
    pub requires_admin: bool,
    pub handoff_only: bool,
    pub scanned_at_unix: u64,
    /// Bounded preview of the largest scanned files for per-file inspection & unchecking.
    pub files: Vec<CleanupCandidate>,
}

impl CleanupScanResult {
    pub fn empty(
        category_id: CleanupCategoryId,
        risk_level: CleanupRiskLevel,
        requires_admin: bool,
        handoff_only: bool,
    ) -> Self {
        Self {
            category_id,
            file_count: 0,
            total_bytes: 0,
            reclaimable_bytes: 0,
            risk_level,
            status: ScanStatus::Idle,
            skipped_count: 0,
            error_count: 0,
            requires_admin,
            handoff_only,
            scanned_at_unix: 0,
            files: Vec::new(),
        }
    }
}

/// Live progress snapshot published from worker thread to UI thread.
#[derive(Debug, Clone, Default)]
pub struct CleanupProgress {
    pub active_category: Option<CleanupCategoryId>,
    pub processed_items: u64,
    pub total_items: u64,
    pub deleted_files: u64,
    pub skipped_files: u64,
    pub failed_files: u64,
    pub actual_freed_bytes: u64,
}

impl CleanupProgress {
    pub fn fraction(&self) -> f32 {
        if self.total_items == 0 {
            0.0
        } else {
            (self.processed_items as f64 / self.total_items as f64).clamp(0.0, 1.0) as f32
        }
    }
}

/// Per-category outcome of a cleanup execution.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct CategoryExecutionResult {
    pub category_id: CleanupCategoryId,
    pub deleted_files: u64,
    pub skipped_files: u64,
    pub failed_files: u64,
    pub already_missing_files: u64,
    pub requires_admin_files: u64,
    pub protected_files: u64,
    pub in_use_files: u64,
    pub actual_freed_bytes: u64,
}

impl CategoryExecutionResult {
    pub fn new(category_id: CleanupCategoryId) -> Self {
        Self {
            category_id,
            deleted_files: 0,
            skipped_files: 0,
            failed_files: 0,
            already_missing_files: 0,
            requires_admin_files: 0,
            protected_files: 0,
            in_use_files: 0,
            actual_freed_bytes: 0,
        }
    }

    pub fn record_outcome(&mut self, outcome: FileActionOutcome, freed_bytes: u64) {
        match outcome {
            FileActionOutcome::Deleted => {
                self.deleted_files += 1;
                self.actual_freed_bytes = self.actual_freed_bytes.saturating_add(freed_bytes);
            }
            FileActionOutcome::Skipped => self.skipped_files += 1,
            FileActionOutcome::Failed => self.failed_files += 1,
            FileActionOutcome::AlreadyMissing => {
                self.already_missing_files += 1;
                self.skipped_files += 1;
            }
            FileActionOutcome::RequiresAdministrator => {
                self.requires_admin_files += 1;
                self.skipped_files += 1;
            }
            FileActionOutcome::Protected => {
                self.protected_files += 1;
                self.skipped_files += 1;
            }
            FileActionOutcome::InUse => {
                self.in_use_files += 1;
                self.skipped_files += 1;
            }
        }
    }
}

/// Complete report produced after a cleanup run.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct CleanupExecutionResult {
    pub operation_id: String,
    pub started_at_unix: u64,
    pub ended_at_unix: u64,
    pub selected_categories: Vec<CleanupCategoryId>,
    pub category_results: Vec<CategoryExecutionResult>,
    pub deleted_files: u64,
    pub skipped_files: u64,
    pub failed_files: u64,
    pub actual_freed_bytes: u64,
    pub status: ExecutionStatus,
}

/// Privacy-safe persistent history entry (never stores personal file paths).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupHistoryRecord {
    pub operation_id: String,
    pub started_at_unix: u64,
    pub ended_at_unix: u64,
    pub selected_categories: Vec<CleanupCategoryId>,
    pub deleted_files: u64,
    pub skipped_files: u64,
    pub failed_files: u64,
    pub actual_freed_bytes: u64,
    pub status: ExecutionStatus,
}

impl From<&CleanupExecutionResult> for CleanupHistoryRecord {
    fn from(res: &CleanupExecutionResult) -> Self {
        Self {
            operation_id: res.operation_id.clone(),
            started_at_unix: res.started_at_unix,
            ended_at_unix: res.ended_at_unix,
            selected_categories: res.selected_categories.clone(),
            deleted_files: res.deleted_files,
            skipped_files: res.skipped_files,
            failed_files: res.failed_files,
            actual_freed_bytes: res.actual_freed_bytes,
            status: res.status,
        }
    }
}

/// Immutable snapshot read by the UI thread on `WM_APP_CLEANER`.
#[derive(Debug, Clone)]
pub struct CleanerSnapshot {
    pub phase: CleanerPhase,
    pub is_elevated: bool,
    pub storage: StorageOverview,
    pub scan_results: Vec<CleanupScanResult>,
    pub has_scanned: bool,
    pub last_scan_unix: u64,
    pub progress: CleanupProgress,
    pub last_report: Option<CleanupExecutionResult>,
    pub history: Vec<CleanupHistoryRecord>,
    pub boosting: bool,
    pub last_boost: Option<crate::cleaner::boost::PcBoostResult>,
    pub processes: Vec<crate::cleaner::boost::ProcessRamEntry>,
    pub startups: Vec<crate::cleaner::boost::StartupAppEntry>,
    pub installed_apps: Vec<crate::cleaner::boost::InstalledAppEntry>,
}

/// Helper to format byte counts cleanly for UI telemetry.
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{} B", bytes)
    }
}

pub fn unix_timestamp_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
