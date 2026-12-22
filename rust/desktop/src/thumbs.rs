//! First frames of videos, made with FFmpeg and kept in the temp folder.

use std::{
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// A small picture of `video`, or `None` if FFmpeg is missing or cannot read it.
pub fn poster(video: &Path) -> Option<PathBuf> {
    frame(video, 0)
}

/// The picture `tenths` of a second into `video`.
pub fn frame(video: &Path, tenths: u64) -> Option<PathBuf> {
    let meta = video.metadata().ok()?;
    let mut hasher = DefaultHasher::new();
    (video, meta.len(), meta.modified().ok(), tenths).hash(&mut hasher);
    let folder = std::env::temp_dir().join("rustyvision-posters");
    std::fs::create_dir_all(&folder).ok()?;
    let target = folder.join(format!("{:016x}.png", hasher.finish()));
    if target.is_file() {
        return Some(target);
    }
    let mut command = ffmpeg();
    command
        .args(["-v", "error", "-y", "-ss"])
        .arg(format!("{}.{}", tenths / 10, tenths % 10))
        .arg("-i")
        .arg(video)
        .args(["-frames:v", "1", "-vf", "scale=480:-2"])
        .arg(&target)
        .stdin(Stdio::null());
    let done = command.status().is_ok_and(|status| status.success());
    (done && target.is_file()).then_some(target)
}

/// FFmpeg from `PATH`, silent and with no console window.
pub(crate) fn ffmpeg() -> Command {
    let mut command = Command::new("ffmpeg");
    command.stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// The loudest moment of each tenth of a second, from 0 to 1.
pub fn waveform(path: &Path) -> anyhow::Result<Vec<f32>> {
    use anyhow::Context as _;
    const RATE: usize = 4000;
    let output = ffmpeg()
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-vn", "-ac", "1", "-ar", "4000", "-f", "u8", "pipe:1"])
        .stdout(std::process::Stdio::piped())
        .output()
        .context("FFmpeg is needed to draw waveforms")?;
    Ok(output
        .stdout
        .chunks(RATE / 10)
        .map(|window| {
            let loudest = window.iter().map(|&s| s.abs_diff(128)).max().unwrap_or(0);
            f32::from(loudest) / 128.
        })
        .collect())
}
