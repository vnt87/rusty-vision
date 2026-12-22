//! Video posters for drawing: asked for once, made in the background.

use std::{collections::HashMap, path::Path, path::PathBuf};

use gpui_kit::*;
use rustyvision::thumbs;

#[derive(Default)]
struct Posters(HashMap<(PathBuf, u64), Option<PathBuf>>);

impl Global for Posters {}

/// The poster for `video`, or `None` until it is ready.
pub fn poster(video: &Path, cx: &mut App) -> Option<PathBuf> {
    frame(video, 0, cx)
}

/// The picture `tenths` of a second in, or `None` until it is ready.
pub fn frame(video: &Path, tenths: u64, cx: &mut App) -> Option<PathBuf> {
    let key = (video.to_owned(), tenths);
    if let Some(known) = cx.default_global::<Posters>().0.get(&key) {
        return known.clone();
    }
    cx.default_global::<Posters>().0.insert(key.clone(), None);
    cx.spawn(async move |cx| {
        let source = key.0.clone();
        let made = cx
            .background_spawn(async move { thumbs::frame(&source, tenths) })
            .await;
        cx.update(|cx| {
            cx.default_global::<Posters>().0.insert(key, made);
            cx.refresh_windows();
        });
    })
    .detach();
    None
}
