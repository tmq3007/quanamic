use std::path::{Path, PathBuf};
use windows::core::PCWSTR;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemSound {
    Connect,
    Charge,
    TimerDone,
    Pick,
    Drop,
}

impl SystemSound {
    pub const fn file_name(self) -> &'static str {
        match self {
            Self::Connect => "connect.wav",
            Self::Charge => "charge.wav",
            Self::TimerDone => "timer_done.wav",
            Self::Pick => "pick.wav",
            Self::Drop => "drop.wav",
        }
    }
}

pub fn resolve_sound_in(dirs: &[PathBuf], sound: SystemSound) -> Option<PathBuf> {
    let fname = sound.file_name();
    for dir in dirs {
        let p = dir.join(fname);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn candidate_sound_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::with_capacity(4);
    if let Some(appdata) = std::env::var_os("APPDATA") {
        dirs.push(PathBuf::from(appdata).join("Quanamic").join("sounds"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            dirs.push(parent.join("sounds"));
            // Also check workspace root when running from target/release/
            if let Some(p2) = parent.parent().and_then(Path::parent).and_then(Path::parent) {
                dirs.push(p2.join("sounds"));
            }
        }
    }
    dirs.push(PathBuf::from("sounds"));
    dirs
}

/// Plays a subtle non-blocking `.wav` cue from `sounds/` (0% CPU, 0 KB retained RAM).
pub fn play_system_sound(sound: SystemSound) {
    let dirs = candidate_sound_dirs();
    let Some(path) = resolve_sound_in(&dirs, sound) else {
        return;
    };
    let wide: Vec<u16> = path
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let _ = PlaySoundW(
            PCWSTR(wide.as_ptr()),
            None,
            SND_FILENAME | SND_ASYNC | SND_NODEFAULT,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_sound_path_resolution() {
        let dir = std::env::temp_dir().join(format!("quanamic_snd_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let f = dir.join("pick.wav");
        std::fs::write(&f, b"RIFF").unwrap();
        let resolved = resolve_sound_in(&[dir.clone()], SystemSound::Pick);
        assert_eq!(resolved, Some(f));
        assert_eq!(resolve_sound_in(&[dir.clone()], SystemSound::Connect), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
