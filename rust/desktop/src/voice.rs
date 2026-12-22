//! Voice input: records the Windows microphone with FFmpeg.

use std::{
    io::Write as _,
    path::{Path, PathBuf},
    process::{Child, Stdio},
};

use anyhow::{Context as _, Result};

use crate::{edits::new_id, thumbs::ffmpeg};

/// The longest one recording may run, in seconds.
const LIMIT: &str = "120";

/// The first audio device in FFmpeg's DirectShow listing.
fn first_microphone(listing: &str) -> Option<&str> {
    let quoted = |line: &'_ str| -> Option<(usize, usize)> {
        let start = line.find('"')? + 1;
        let end = start + line[start..].find('"')?;
        Some((start, end))
    };
    let mut audio_section = false;
    for line in listing.lines() {
        if line.contains("DirectShow audio devices") {
            audio_section = true;
        }
        if line.contains("Alternative name") {
            continue;
        }
        // Newer builds mark each device; older ones group them.
        if (audio_section || line.trim_end().ends_with("(audio)"))
            && let Some((start, end)) = quoted(line)
        {
            return Some(&line[start..end]);
        }
    }
    None
}

fn microphone() -> Result<String> {
    let listing = ffmpeg()
        .args(["-hide_banner", "-list_devices", "true", "-f", "dshow"])
        .args(["-i", "dummy"])
        .stderr(Stdio::piped())
        .output()
        .context("FFmpeg is needed to record")?;
    let listing = String::from_utf8_lossy(&listing.stderr);
    first_microphone(&listing)
        .map(str::to_owned)
        .context("No microphone was found")
}

/// A recording in progress. Dropping it stops FFmpeg and deletes the file.
pub struct Recording {
    child: Child,
    file: PathBuf,
}

impl Recording {
    pub fn start() -> Result<Self> {
        let device = microphone()?;
        let file = std::env::temp_dir().join(format!("{}.wav", new_id("voice")));
        let child = ffmpeg()
            .args(["-v", "error", "-y", "-f", "dshow", "-i"])
            .arg(format!("audio={device}"))
            .args(["-t", LIMIT, "-ac", "1", "-ar", "16000"])
            .arg(&file)
            .stdin(Stdio::piped())
            .spawn()?;
        Ok(Self { child, file })
    }

    /// Ends the recording and returns the WAV file while `self` lives.
    pub fn stop(&mut self) -> Result<&Path> {
        if let Some(mut input) = self.child.stdin.take() {
            // FFmpeg finishes the file when told to quit. It may have already.
            if let Err(error) = input.write_all(b"q") {
                eprintln!("FFmpeg had stopped: {error}");
            }
        }
        self.child.wait()?;
        anyhow::ensure!(self.file.exists(), "Nothing was recorded");
        Ok(&self.file)
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        if let Ok(None) = self.child.try_wait()
            && let Err(error) = self.child.kill().and_then(|()| self.child.wait().map(drop))
        {
            eprintln!("The recorder is still running: {error}");
        }
        if self.file.exists()
            && let Err(error) = std::fs::remove_file(&self.file)
        {
            eprintln!("Recording left behind: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::first_microphone;

    #[test]
    fn finds_the_microphone_in_both_listing_styles() {
        let new = "[dshow @ 1] \"Camera\" (video)\n[dshow @ 1]   Alternative name \"@x\"\n\
                   [dshow @ 1] \"Microphone (USB)\" (audio)\n";
        assert_eq!(first_microphone(new), Some("Microphone (USB)"));
        let old = "[dshow] DirectShow video devices\n[dshow]  \"Camera\"\n\
                   [dshow] DirectShow audio devices\n[dshow]  \"Line in\"\n";
        assert_eq!(first_microphone(old), Some("Line in"));
        assert_eq!(first_microphone("[dshow] \"Camera\" (video)"), None);
    }
}
