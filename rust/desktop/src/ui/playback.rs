//! A video playing inside the window.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use gpui_kit::*;
use rustyvision::video::{HEIGHT, Next, Stream, WIDTH};

/// The video reached its end.
pub struct Finished;

pub struct Playback {
    stream: Option<Stream>,
    picture: Option<Arc<RenderImage>>,
    error: Option<SharedString>,
    path: PathBuf,
    /// Seconds into the file, counted from the frames shown.
    pub position: f64,
    resumed_at: std::time::Instant,
    resumed_from: f64,
    paused: bool,
}

impl EventEmitter<Finished> for Playback {}

impl Playback {
    pub fn new(path: &Path, cx: &mut Context<Self>) -> Self {
        let (stream, error) = match Stream::open(path, true) {
            Ok(stream) => (Some(stream), None),
            Err(error) => (None, Some(format!("{error:#}").into())),
        };
        Self::run(cx);
        cx.on_release(|this, cx| {
            if let Some(picture) = this.picture.take() {
                cx.drop_image(picture, None);
            }
        })
        .detach();
        Self {
            stream,
            picture: None,
            error,
            path: path.to_owned(),
            position: 0.,
            resumed_at: std::time::Instant::now(),
            resumed_from: 0.,
            paused: false,
        }
    }

    /// Holds the picture still and silent, or carries on from there.
    pub fn set_paused(&mut self, paused: bool, cx: &mut Context<Self>) {
        if self.paused == paused {
            return;
        }
        self.paused = paused;
        if paused {
            // Dropping the stream stops both players; the picture stays.
            self.stream = None;
            return;
        }
        match Stream::open_at(&self.path, true, self.position) {
            Ok(stream) => {
                self.stream = Some(stream);
                self.resumed_at = std::time::Instant::now();
                self.resumed_from = self.position;
                Self::run(cx);
            }
            Err(error) => self.error = Some(format!("{error:#}").into()),
        }
    }

    fn run(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(30))
                    .await;
                // Ends with the video, when paused, or when nobody shows it.
                let Ok(true) = this.update(cx, |this, cx| this.advance(cx)) else {
                    break;
                };
            }
        })
        .detach();
    }

    /// Takes the next picture. False once there will be no more.
    fn advance(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(stream) = &mut self.stream else {
            return false;
        };
        match stream.poll() {
            Next::Frame(data) => {
                // Frames arrive at playing speed, so the clock is the position.
                self.position = self.resumed_from + self.resumed_at.elapsed().as_secs_f64();
                if let Some(frame) = image::RgbaImage::from_raw(WIDTH, HEIGHT, data) {
                    let frame = image::Frame::new(frame);
                    let next = Arc::new(RenderImage::new(smallvec::smallvec![frame]));
                    // Each frame is a new texture, so the last one is freed.
                    if let Some(last) = self.picture.replace(next) {
                        cx.drop_image(last, None);
                    }
                    cx.notify();
                }
                true
            }
            Next::Waiting => true,
            Next::Ended => {
                self.stream = None;
                cx.emit(Finished);
                false
            }
        }
    }
}

impl Render for Playback {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .children(self.picture.clone().map(|picture| {
                img(ImageSource::Render(picture))
                    .size_full()
                    .object_fit(ObjectFit::Contain)
            }))
            .children(self.error.clone())
    }
}
