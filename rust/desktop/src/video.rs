//! Video frames streamed from FFmpeg at playing speed, with `ffplay` for sound.

use std::{
    io::Read as _,
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc::{Receiver, TryRecvError, sync_channel},
};

use anyhow::{Context as _, Result};

use crate::thumbs::ffmpeg;

pub const WIDTH: u32 = 960;
pub const HEIGHT: u32 = 540;

pub enum Next {
    /// A picture in BGRA, `WIDTH` by `HEIGHT`.
    Frame(Vec<u8>),
    /// Nothing new yet.
    Waiting,
    Ended,
}

/// One playing video. Dropping it stops picture and sound.
pub struct Stream {
    picture: Child,
    sound: Option<Child>,
    frames: Receiver<Vec<u8>>,
}

fn stop(child: &mut Child) {
    if let Ok(None) = child.try_wait()
        && let Err(error) = child.kill().and_then(|()| child.wait().map(drop))
    {
        eprintln!("A player is still running: {error}");
    }
}

impl Stream {
    pub fn open(path: &Path, with_sound: bool) -> Result<Self> {
        Self::open_at(path, with_sound, 0.)
    }

    /// Starts `from` seconds into the file.
    pub fn open_at(path: &Path, with_sound: bool, from: f64) -> Result<Self> {
        let fit = format!(
            "scale={WIDTH}:{HEIGHT}:force_original_aspect_ratio=decrease,\
             pad={WIDTH}:{HEIGHT}:(ow-iw)/2:(oh-ih)/2,fps=24"
        );
        let mut picture = ffmpeg()
            .args(["-v", "error", "-re", "-ss", &from.to_string(), "-i"])
            .arg(path)
            .args(["-an", "-vf", &fit, "-f", "rawvideo", "-pix_fmt", "bgra"])
            .arg("pipe:1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .context("FFmpeg is needed to play video here")?;
        let mut output = picture.stdout.take().context("FFmpeg gave no output")?;
        let (send, frames) = sync_channel(2);
        std::thread::spawn(move || {
            let mut frame = vec![0; (WIDTH * HEIGHT * 4) as usize];
            // Ends with the file, or when the stream is dropped.
            while output.read_exact(&mut frame).is_ok() && send.send(frame.clone()).is_ok() {}
        });
        Ok(Self {
            picture,
            // Without `ffplay` the video still plays, silently.
            sound: with_sound.then(|| sound(path, from)).flatten(),
            frames,
        })
    }

    /// The newest picture that is due, skipping any the caller was late for.
    pub fn poll(&mut self) -> Next {
        let mut latest = Next::Waiting;
        loop {
            match self.frames.try_recv() {
                Ok(frame) => latest = Next::Frame(frame),
                Err(TryRecvError::Empty) => return latest,
                Err(TryRecvError::Disconnected) => {
                    return match latest {
                        Next::Waiting => Next::Ended,
                        frame => frame,
                    };
                }
            }
        }
    }
}

fn sound(path: &Path, from: f64) -> Option<Child> {
    let mut command = Command::new("ffplay");
    command
        .args(["-nodisp", "-autoexit", "-vn", "-loglevel", "quiet", "-ss"])
        .arg(from.to_string())
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command.spawn().ok()
}

impl Drop for Stream {
    fn drop(&mut self) {
        stop(&mut self.picture);
        if let Some(sound) = &mut self.sound {
            stop(sound);
        }
    }
}
