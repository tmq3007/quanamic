// Quanamic — Local Persistent Cleanup History
// Copyright (C) 2026 tmq3007 <tmq3007@gmail.com>
// SPDX-License-Identifier: GPL-3.0-only

use crate::cleaner::models::CleanupHistoryRecord;
use std::fs;
use std::path::PathBuf;

const MAX_HISTORY_RECORDS: usize = 50;
const MAX_HISTORY_FILE_BYTES: u64 = 256 * 1024;

#[derive(Debug, Clone)]
pub struct CleanupHistoryStore {
    path: PathBuf,
}

impl CleanupHistoryStore {
    pub fn default_store() -> Self {
        Self {
            path: default_history_path(),
        }
    }

    #[cfg(test)]
    pub fn with_path(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn load(&self) -> Vec<CleanupHistoryRecord> {
        if let Ok(meta) = fs::metadata(&self.path) {
            if meta.len() > MAX_HISTORY_FILE_BYTES {
                return Vec::new();
            }
        }
        let Ok(raw) = fs::read_to_string(&self.path) else {
            return Vec::new();
        };
        serde_json::from_str::<Vec<CleanupHistoryRecord>>(&raw).unwrap_or_default()
    }

    pub fn append(&self, record: CleanupHistoryRecord) -> std::io::Result<Vec<CleanupHistoryRecord>> {
        let mut records = self.load();
        records.insert(0, record);
        records.truncate(MAX_HISTORY_RECORDS);
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(&records)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        fs::write(&self.path, json)?;
        Ok(records)
    }
}

fn default_history_path() -> PathBuf {
    let base = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    base.join("Quanamic").join("cleaner_history.json")
}
