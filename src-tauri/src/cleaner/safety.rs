// Quanamic — System Cleaner Safety & Path Validation
// Copyright (C) 2026 tmq3007 <tmq3007@gmail.com>
// SPDX-License-Identifier: GPL-3.0-only

use crate::cleaner::models::FileActionOutcome;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

#[cfg(windows)]
use std::os::windows::fs::MetadataExt;

/// Win32 `FILE_ATTRIBUTE_REPARSE_POINT` (covers symlinks, NTFS directory junctions, mount points).
pub const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
/// Win32 `FILE_ATTRIBUTE_SYSTEM`
#[allow(dead_code)]
pub const FILE_ATTRIBUTE_SYSTEM: u32 = 0x0000_0004;

/// Defense-in-depth validator ensuring cleanup operations never escape approved roots,
/// never follow symlinks/junctions, and never touch protected OS or user directories.
#[derive(Debug, Clone)]
pub struct CleanupSafetyValidator {
    protected_roots: Vec<PathBuf>,
    temp_min_age: Duration,
}

impl CleanupSafetyValidator {
    /// Constructs a production validator populated with Windows & user protected directories.
    pub fn for_system(temp_min_age_hours: u32) -> Self {
        let mut raw_protected: Vec<PathBuf> = Vec::new();

        // Windows core system directories
        if let Ok(windir) = std::env::var("SystemRoot").or_else(|_| std::env::var("WINDIR")) {
            let win = PathBuf::from(windir);
            raw_protected.push(win.join("System32"));
            raw_protected.push(win.join("SysWOW64"));
            raw_protected.push(win.join("WinSxS"));
            raw_protected.push(win.join("Boot"));
            raw_protected.push(win.join("Fonts"));
            raw_protected.push(win.join("explorer.exe"));
        }

        // Program Files & ProgramData
        for var in ["ProgramFiles", "ProgramFiles(x86)", "ProgramData"] {
            if let Ok(val) = std::env::var(var) {
                raw_protected.push(PathBuf::from(val));
            }
        }

        // Personal user directories (never touch!)
        if let Ok(profile) = std::env::var("USERPROFILE") {
            let home = PathBuf::from(profile);
            for sub in [
                "Documents",
                "Desktop",
                "Downloads",
                "Pictures",
                "Videos",
                "Music",
                "OneDrive",
            ] {
                raw_protected.push(home.join(sub));
            }
        }

        // Active application installation & config data
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                raw_protected.push(dir.to_path_buf());
            }
        }
        if let Ok(appdata) = std::env::var("APPDATA") {
            raw_protected.push(PathBuf::from(appdata).join("Quanamic"));
        }

        // Protect active .NET single-file extraction folder inside %TEMP%
        if let Ok(temp) = std::env::var("TEMP").or_else(|_| std::env::var("TMP")) {
            raw_protected.push(PathBuf::from(temp).join(".net"));
        }

        Self::with_protected_roots(
            raw_protected,
            Duration::from_secs(u64::from(temp_min_age_hours) * 3600),
        )
    }

    /// Constructs a validator with explicit protected roots (ideal for isolated unit/security tests).
    pub fn with_protected_roots(roots: Vec<PathBuf>, temp_min_age: Duration) -> Self {
        let mut canonical_roots = Vec::with_capacity(roots.len());
        for r in roots {
            if let Ok(c) = fs::canonicalize(&r) {
                canonical_roots.push(c);
            } else {
                // Keep normalized fallback in case a protected path does not exist yet
                canonical_roots.push(r);
            }
        }
        Self {
            protected_roots: canonical_roots,
            temp_min_age,
        }
    }

    #[allow(dead_code)]
    pub fn temp_min_age(&self) -> Duration {
        self.temp_min_age
    }

    /// Rejects explicit path traversal (`..`) and raw Win32 device prefixes (`\\.\`, `\\?\GLOBALROOT`).
    pub fn has_unsafe_path_syntax(path: &Path) -> bool {
        let raw = path.to_string_lossy();
        let upper = raw.to_ascii_uppercase();
        if upper.starts_with(r"\\.\") || upper.starts_with(r"\\?\GLOBALROOT") {
            return true;
        }
        for comp in path.components() {
            if matches!(comp, Component::ParentDir) {
                return true;
            }
        }
        false
    }

    /// Returns true if `path` is a symlink, NTFS junction, or reparse point (without following it).
    pub fn is_reparse_point(path: &Path) -> bool {
        match fs::symlink_metadata(path) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return true;
                }
                #[cfg(windows)]
                {
                    (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
                }
                #[cfg(not(windows))]
                {
                    false
                }
            }
            Err(_) => false,
        }
    }

    /// Case-insensitive component-wise containment check on Windows.
    /// Prevents string-prefix bypasses such as `C:\Temp2` matching `C:\Temp`.
    pub fn is_path_within(candidate: &Path, root: &Path) -> bool {
        let mut cand_iter = candidate.components();
        for root_comp in root.components() {
            match cand_iter.next() {
                Some(c) => {
                    let a = c.as_os_str().to_string_lossy().to_ascii_lowercase();
                    let b = root_comp.as_os_str().to_string_lossy().to_ascii_lowercase();
                    if a != b {
                        return false;
                    }
                }
                None => return false,
            }
        }
        true
    }

    /// Checks whether a canonicalized path falls inside any protected directory.
    pub fn is_protected_path(&self, canonical_path: &Path) -> bool {
        self.protected_roots
            .iter()
            .any(|protected| Self::is_path_within(canonical_path, protected))
    }

    /// Validates that `candidate` is safe to inspect or delete under one of `approved_roots`.
    /// When `enforce_age` is true, files modified more recently than `temp_min_age` are skipped.
    pub fn validate_target(
        &self,
        candidate: &Path,
        approved_roots: &[PathBuf],
        enforce_age: bool,
    ) -> Result<fs::Metadata, FileActionOutcome> {
        if approved_roots.is_empty() || Self::has_unsafe_path_syntax(candidate) {
            return Err(FileActionOutcome::Protected);
        }

        // Check symlink/reparse metadata BEFORE any canonicalize() call (which would resolve links).
        let meta = match fs::symlink_metadata(candidate) {
            Ok(m) => m,
            Err(e) => return Err(classify_io_error(&e)),
        };

        if meta.file_type().is_symlink() {
            return Err(FileActionOutcome::Protected);
        }
        #[cfg(windows)]
        if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            return Err(FileActionOutcome::Protected);
        }

        // Canonicalize parent directory + filename to verify true containment without following final link.
        let parent = candidate.parent().ok_or(FileActionOutcome::Protected)?;
        let file_name = candidate.file_name().ok_or(FileActionOutcome::Protected)?;
        let canonical_parent = fs::canonicalize(parent).map_err(|e| classify_io_error(&e))?;
        let canonical_candidate = canonical_parent.join(file_name);

        // Must be strictly inside at least one approved canonical root (never the root itself).
        let mut inside_approved = false;
        for root in approved_roots {
            if let Ok(canon_root) = fs::canonicalize(root) {
                if Self::is_path_within(&canonical_candidate, &canon_root)
                    && !paths_equal_ci(&canonical_candidate, &canon_root)
                {
                    inside_approved = true;
                    break;
                }
            }
        }
        if !inside_approved {
            return Err(FileActionOutcome::Protected);
        }

        // Must never intersect protected OS / user / app directories.
        if self.is_protected_path(&canonical_candidate) {
            return Err(FileActionOutcome::Protected);
        }

        // Optional file-age guard for Temp directories.
        if enforce_age && !self.temp_min_age.is_zero() && meta.is_file() {
            if let Ok(modified) = meta.modified() {
                if let Ok(age) = SystemTime::now().duration_since(modified) {
                    if age < self.temp_min_age {
                        return Err(FileActionOutcome::Skipped);
                    }
                } else {
                    // Future timestamp — treat conservatively as active
                    return Err(FileActionOutcome::Skipped);
                }
            }
        }

        Ok(meta)
    }

    /// Validates a directory before recursing into it during scanning or empty-dir pruning.
    pub fn validate_directory_for_traversal(
        &self,
        dir: &Path,
        approved_roots: &[PathBuf],
    ) -> Result<(), FileActionOutcome> {
        if Self::has_unsafe_path_syntax(dir) {
            return Err(FileActionOutcome::Protected);
        }
        let meta = fs::symlink_metadata(dir).map_err(|e| classify_io_error(&e))?;
        if !meta.is_dir() || meta.file_type().is_symlink() {
            return Err(FileActionOutcome::Protected);
        }
        #[cfg(windows)]
        if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            return Err(FileActionOutcome::Protected);
        }

        let canonical_dir = fs::canonicalize(dir).map_err(|e| classify_io_error(&e))?;
        let inside_approved = approved_roots.iter().any(|root| {
            fs::canonicalize(root)
                .map(|cr| Self::is_path_within(&canonical_dir, &cr))
                .unwrap_or(false)
        });
        if !inside_approved || self.is_protected_path(&canonical_dir) {
            return Err(FileActionOutcome::Protected);
        }
        Ok(())
    }
}

pub fn paths_equal_ci(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
}

/// Maps Win32 / std::io errors to explicit `FileActionOutcome` values.
pub fn classify_io_error(err: &std::io::Error) -> FileActionOutcome {
    if let Some(code) = err.raw_os_error() {
        match code {
            2 | 3 => return FileActionOutcome::AlreadyMissing, // ERROR_FILE_NOT_FOUND / ERROR_PATH_NOT_FOUND
            5 | 1314 => return FileActionOutcome::RequiresAdministrator, // ERROR_ACCESS_DENIED / ERROR_PRIVILEGE_NOT_HELD
            32 | 33 => return FileActionOutcome::InUse, // ERROR_SHARING_VIOLATION / ERROR_LOCK_VIOLATION
            _ => {}
        }
    }
    match err.kind() {
        std::io::ErrorKind::NotFound => FileActionOutcome::AlreadyMissing,
        std::io::ErrorKind::PermissionDenied => FileActionOutcome::RequiresAdministrator,
        _ => FileActionOutcome::Failed,
    }
}
