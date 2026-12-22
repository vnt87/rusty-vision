//! The video editor's timeline, in the original's saved shape
//! (`editorTimeline`), and the edits made to it.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::edits::new_id;

pub const TRACKS: [(&str, &str); 3] = [
    ("video", "V1 Video"),
    ("audio-vo", "A1 Voiceover"),
    ("audio-bgm", "A2 Music / SFX"),
];

/// How long a still picture stays on screen.
const STILL_SECONDS: f64 = 3.;
const SHORTEST: f64 = 0.2;

/// What a pointer drag on a timeline block changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grip {
    Move,
    Start,
    End,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Clip {
    pub id: String,
    pub label: String,
    pub track: String,
    pub asset_path: String,
    /// `video`, `image` or `audio`.
    pub kind: String,
    pub start_sec: f64,
    pub duration_sec: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_duration_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trim_start_sec: Option<f64>,
    /// Where in the source the clip ends.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trim_end_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub muted: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filter_preset: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transition_in: Option<String>,
    /// Fields this app does not edit, kept as they were.
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Clip {
    pub fn end(&self) -> f64 {
        self.start_sec + self.duration_sec
    }

    pub fn speed(&self) -> f64 {
        self.speed.unwrap_or(1.).max(0.1)
    }

    fn trim_start(&self) -> f64 {
        self.trim_start_sec.unwrap_or(0.)
    }

    fn trim_end(&self) -> f64 {
        self.trim_end_sec
            .unwrap_or_else(|| self.trim_start() + self.duration_sec * self.speed())
    }

    fn fit_duration(&mut self) {
        if self.kind != "image" {
            self.duration_sec = (self.trim_end() - self.trim_start()) / self.speed();
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Subtitle {
    pub id: String,
    pub start_sec: f64,
    pub end_sec: f64,
    pub text: String,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Timeline {
    pub aspect_ratio: String,
    pub fps: u32,
    pub resolution: String,
    pub clips: Vec<Clip>,
    pub subtitles: Vec<Subtitle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub burn_subtitles: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keep_clip_audio: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level_audio: Option<bool>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Default for Timeline {
    fn default() -> Self {
        Self {
            aspect_ratio: "16:9".to_owned(),
            fps: 24,
            resolution: "720p".to_owned(),
            clips: Vec::new(),
            subtitles: Vec::new(),
            burn_subtitles: None,
            keep_clip_audio: None,
            level_audio: None,
            rest: Map::new(),
        }
    }
}

/// Sound effects share the music track.
fn on_track(clip: &Clip, track: &str) -> bool {
    clip.track == track || (track == "audio-bgm" && clip.track == "audio-sfx")
}

fn srt_time(seconds: f64) -> String {
    let millis = (seconds.max(0.) * 1000.).round() as u64;
    format!(
        "{:02}:{:02}:{:02},{:03}",
        millis / 3_600_000,
        millis / 60_000 % 60,
        millis / 1000 % 60,
        millis % 1000
    )
}

fn srt_seconds(stamp: &str) -> Option<f64> {
    // Position hints may follow the end time.
    let stamp = stamp.split_whitespace().next()?.replace(',', ".");
    stamp.split(':').try_fold(0., |total, part| {
        Some(total * 60. + part.parse::<f64>().ok()?)
    })
}

impl Timeline {
    pub fn duration(&self) -> f64 {
        let clips = self.clips.iter().map(Clip::end);
        let subtitles = self.subtitles.iter().map(|s| s.end_sec);
        clips.chain(subtitles).fold(0., f64::max)
    }

    pub fn clip(&self, id: &str) -> Option<&Clip> {
        self.clips.iter().find(|c| c.id == id)
    }

    fn track_end(&self, track: &str) -> f64 {
        self.clips
            .iter()
            .filter(|c| c.track == track)
            .map(Clip::end)
            .fold(0., f64::max)
    }

    /// Whether every clip of a track is silent.
    pub fn muted(&self, track: &str) -> bool {
        let mut clips = self.clips.iter().filter(|c| on_track(c, track)).peekable();
        clips.peek().is_some() && clips.all(|c| c.muted == Some(true))
    }

    pub fn toggle_mute(&mut self, track: &str) {
        let silent = !self.muted(track);
        for clip in self.clips.iter_mut().filter(|c| on_track(c, track)) {
            clip.muted = Some(silent);
        }
    }

    pub fn to_srt(&self) -> String {
        let mut lines = self.subtitles.clone();
        lines.sort_by(|a, b| a.start_sec.total_cmp(&b.start_sec));
        lines
            .iter()
            .enumerate()
            .map(|(index, line)| {
                format!(
                    "{}\n{} --> {}\n{}\n\n",
                    index + 1,
                    srt_time(line.start_sec),
                    srt_time(line.end_sec),
                    line.text
                )
            })
            .collect()
    }

    /// Adds the cues of an SRT file and says how many there were.
    pub fn add_srt(&mut self, text: &str) -> usize {
        let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
        let mut added = 0;
        for block in text.split("\n\n") {
            let mut lines = block.lines().skip_while(|l| !l.contains("-->"));
            let Some((from, to)) = lines.next().and_then(|l| l.split_once("-->")) else {
                continue;
            };
            let (Some(from), Some(to)) = (srt_seconds(from), srt_seconds(to)) else {
                continue;
            };
            let words = lines.collect::<Vec<_>>().join("\n");
            if words.trim().is_empty() || to <= from {
                continue;
            }
            let id = self.add_subtitle(from, words.trim());
            if let Some(line) = self.subtitles.iter_mut().find(|s| s.id == id) {
                line.end_sec = to;
            }
            added += 1;
        }
        added
    }

    /// Appends a file to the end of its track and returns the new clip's id.
    /// `seconds` is the file's length; stills have none.
    pub fn add(&mut self, label: &str, path: &str, kind: &str, seconds: Option<f64>) -> String {
        let track = if kind == "audio" { "audio-vo" } else { "video" };
        let length = seconds.filter(|s| *s > 0.);
        let id = new_id("clip");
        self.clips.push(Clip {
            id: id.clone(),
            label: label.to_owned(),
            track: track.to_owned(),
            asset_path: path.to_owned(),
            kind: kind.to_owned(),
            start_sec: self.track_end(track),
            duration_sec: length.unwrap_or(STILL_SECONDS),
            source_duration_sec: length,
            ..Clip::default()
        });
        id
    }

    pub fn remove(&mut self, id: &str) {
        self.clips.retain(|c| c.id != id);
        self.subtitles.retain(|s| s.id != id);
    }

    /// Cuts the clip in two at `at` seconds on the timeline.
    pub fn split(&mut self, id: &str, at: f64) -> bool {
        let Some(index) = self.clips.iter().position(|c| c.id == id) else {
            return false;
        };
        let clip = &self.clips[index];
        if at - clip.start_sec < SHORTEST || clip.end() - at < SHORTEST {
            return false;
        }
        let cut = clip.trim_start() + (at - clip.start_sec) * clip.speed();
        let mut second = clip.clone();
        second.id = new_id("clip");
        second.start_sec = at;
        second.duration_sec = clip.end() - at;
        if second.kind != "image" {
            second.trim_start_sec = Some(cut);
            second.trim_end_sec = Some(clip.trim_end());
        }
        let first = &mut self.clips[index];
        first.duration_sec = at - first.start_sec;
        if first.kind != "image" {
            first.trim_start_sec = Some(first.trim_start());
            first.trim_end_sec = Some(cut);
        }
        self.clips.insert(index + 1, second);
        true
    }

    /// Places a copy right after the clip, pushing later clips of the track on.
    pub fn duplicate(&mut self, id: &str) -> Option<String> {
        let mut copy = self.clip(id)?.clone();
        let (from, length) = (copy.end(), copy.duration_sec);
        for clip in &mut self.clips {
            if clip.track == copy.track && clip.start_sec >= from {
                clip.start_sec += length;
            }
        }
        copy.id = new_id("clip");
        copy.start_sec = from;
        let new = copy.id.clone();
        self.clips.push(copy);
        Some(new)
    }

    /// Moves every clip up against the one before it, track by track.
    pub fn close_gaps(&mut self) {
        self.clips
            .sort_by(|a, b| a.start_sec.total_cmp(&b.start_sec));
        for (track, _) in TRACKS {
            let mut at = 0.;
            for clip in self.clips.iter_mut().filter(|c| c.track == track) {
                clip.start_sec = at;
                at += clip.duration_sec;
            }
        }
    }

    /// Swaps a clip with its neighbour on the same track and closes gaps.
    pub fn shift(&mut self, id: &str, later: bool) {
        self.clips
            .sort_by(|a, b| a.start_sec.total_cmp(&b.start_sec));
        let Some(index) = self.clips.iter().position(|c| c.id == id) else {
            return;
        };
        let track = self.clips[index].track.clone();
        let mut same = (0..self.clips.len()).filter(|&i| self.clips[i].track == track);
        let other = if later {
            same.find(|&i| i > index)
        } else {
            same.take_while(|&i| i < index).last()
        };
        if let Some(other) = other {
            let first = self.clips[index.min(other)].start_sec;
            let (a, b) = (index.min(other), index.max(other));
            let length = self.clips[b].duration_sec;
            self.clips[b].start_sec = first;
            self.clips[a].start_sec = first + length;
        }
    }

    /// Changes the in or out point of a video or audio clip by `by` seconds.
    pub fn trim(&mut self, id: &str, at_end: bool, by: f64) {
        let Some(clip) = self.clips.iter_mut().find(|c| c.id == id) else {
            return;
        };
        if clip.kind == "image" {
            clip.duration_sec = (clip.duration_sec + by).max(SHORTEST);
            return;
        }
        let (start, end) = (clip.trim_start(), clip.trim_end());
        let limit = clip.source_duration_sec.unwrap_or(f64::MAX);
        let (start, end) = if at_end {
            (start, (end + by).clamp(start + SHORTEST, limit.max(end)))
        } else {
            ((start + by).clamp(0., end - SHORTEST), end)
        };
        clip.trim_start_sec = Some(start);
        clip.trim_end_sec = Some(end);
        clip.fit_duration();
    }

    /// Where the beats of the music clips fall on the timeline, leaving out
    /// the clip `except`. `beats` holds seconds into each file, by its path.
    pub fn beat_times(&self, beats: &HashMap<String, Vec<f64>>, except: Option<&str>) -> Vec<f64> {
        self.clips
            .iter()
            .filter(|c| c.track == "audio-bgm" && Some(c.id.as_str()) != except)
            .flat_map(|c| {
                let times = beats.get(&c.asset_path).map_or(&[][..], Vec::as_slice);
                times
                    .iter()
                    .map(|beat| c.start_sec + (beat - c.trim_start()) / c.speed())
                    .filter(|at| (c.start_sec..=c.end()).contains(at))
            })
            .collect()
    }

    /// Moves a clip or subtitle, or one of its edges, by `by` seconds. For a
    /// clip, an edge of another block on the track, one of `points` or zero
    /// pulls within `snap`.
    pub fn drag(&mut self, id: &str, grip: Grip, by: f64, snap: f64, points: &[f64]) {
        let snapped = |at: f64, edges: &[f64]| {
            let near = edges.iter().copied().chain([0.]);
            near.filter(|e| (e - at).abs() <= snap)
                .min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs()))
        };
        if let Some(line) = self.subtitles.iter_mut().find(|s| s.id == id) {
            let length = line.end_sec - line.start_sec;
            match grip {
                Grip::Move => {
                    line.start_sec = (line.start_sec + by).max(0.);
                    line.end_sec = line.start_sec + length;
                }
                Grip::Start => {
                    line.start_sec = (line.start_sec + by).clamp(0., line.end_sec - SHORTEST);
                }
                Grip::End => line.end_sec = (line.end_sec + by).max(line.start_sec + SHORTEST),
            }
            return;
        }
        let Some(clip) = self.clip(id).cloned() else {
            return;
        };
        let edges: Vec<f64> = self
            .clips
            .iter()
            .filter(|c| c.id != id && c.track == clip.track)
            .flat_map(|c| [c.start_sec, c.end()])
            .chain(points.iter().copied())
            .collect();
        match grip {
            Grip::Move => {
                let wanted = (clip.start_sec + by).max(0.);
                // Either end of the clip may catch.
                let start = snapped(wanted, &edges)
                    .or_else(|| {
                        let end = snapped(wanted + clip.duration_sec, &edges)?;
                        Some((end - clip.duration_sec).max(0.))
                    })
                    .unwrap_or(wanted);
                if let Some(clip) = self.clips.iter_mut().find(|c| c.id == id) {
                    clip.start_sec = start;
                }
            }
            Grip::Start => {
                let end = clip.end();
                let wanted = clip.start_sec + by;
                let by = snapped(wanted, &edges).map_or(by, |at| at - clip.start_sec);
                // The source in point moves at the clip's speed.
                self.trim(id, false, by * clip.speed());
                if let Some(clip) = self.clips.iter_mut().find(|c| c.id == id) {
                    clip.start_sec = (end - clip.duration_sec).max(0.);
                }
            }
            Grip::End => {
                let by = snapped(clip.end() + by, &edges).map_or(by, |at| at - clip.end());
                self.trim(id, true, by * clip.speed());
            }
        }
    }

    pub fn set_speed(&mut self, id: &str, speed: f64) {
        if let Some(clip) = self.clips.iter_mut().find(|c| c.id == id) {
            let end = clip.trim_end();
            clip.trim_start_sec = Some(clip.trim_start());
            clip.trim_end_sec = Some(end);
            clip.speed = Some(speed);
            clip.fit_duration();
        }
    }

    pub fn add_subtitle(&mut self, at: f64, text: &str) -> String {
        let id = new_id("sub");
        self.subtitles.push(Subtitle {
            id: id.clone(),
            start_sec: at,
            end_sec: at + 2.,
            text: text.to_owned(),
            rest: Map::new(),
        });
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_clips() -> (Timeline, String, String) {
        let mut line = Timeline::default();
        let a = line.add("a", "a.mp4", "video", Some(4.));
        let b = line.add("b", "b.mp4", "video", Some(6.));
        (line, a, b)
    }

    #[test]
    fn clips_queue_up_on_their_track() {
        let (mut line, _, b) = two_clips();
        assert_eq!(line.clip(&b).unwrap().start_sec, 4.);
        line.add("v", "v.mp3", "audio", Some(2.));
        assert_eq!(line.clips[2].start_sec, 0.);
        assert_eq!(line.duration(), 10.);
    }

    #[test]
    fn split_cuts_the_source_at_the_same_point() {
        let (mut line, a, _) = two_clips();
        assert!(line.split(&a, 1.5));
        assert!(!line.split(&a, 0.05));
        let (first, second) = (&line.clips[0], &line.clips[1]);
        assert_eq!((first.duration_sec, first.trim_end_sec), (1.5, Some(1.5)));
        assert_eq!(
            (second.trim_start_sec, second.trim_end_sec),
            (Some(1.5), Some(4.))
        );
        assert_eq!(second.start_sec, 1.5);
    }

    #[test]
    fn trim_and_speed_set_the_length() {
        let (mut line, a, _) = two_clips();
        line.trim(&a, false, 1.);
        line.trim(&a, true, 9.);
        assert_eq!(line.clip(&a).unwrap().duration_sec, 3.);
        line.set_speed(&a, 2.);
        assert_eq!(line.clip(&a).unwrap().duration_sec, 1.5);
    }

    #[test]
    fn shifting_and_duplicating_keep_the_track_packed() {
        let (mut line, a, b) = two_clips();
        line.shift(&b, false);
        assert_eq!(line.clip(&b).unwrap().start_sec, 0.);
        assert_eq!(line.clip(&a).unwrap().start_sec, 6.);
        let copy = line.duplicate(&b).unwrap();
        assert_eq!(line.clip(&copy).unwrap().start_sec, 6.);
        assert_eq!(line.clip(&a).unwrap().start_sec, 12.);
        line.remove(&copy);
        line.close_gaps();
        assert_eq!(line.duration(), 10.);
    }

    #[test]
    fn dragging_moves_snaps_and_trims() {
        let (mut line, a, b) = two_clips();
        line.drag(&b, Grip::Move, 1.0, 0.2, &[]);
        assert_eq!(line.clip(&b).unwrap().start_sec, 5.);
        line.drag(&b, Grip::Move, -0.9, 0.2, &[]);
        assert_eq!(line.clip(&b).unwrap().start_sec, 4.);
        line.drag(&a, Grip::Start, 1.0, 0., &[]);
        let first = line.clip(&a).unwrap();
        assert_eq!((first.start_sec, first.duration_sec), (1., 3.));
        line.drag(&a, Grip::End, -1.0, 0., &[]);
        assert_eq!(line.clip(&a).unwrap().duration_sec, 2.);
    }

    #[test]
    fn subtitles_round_trip_through_srt() {
        let mut timeline = Timeline::default();
        let file = "\u{feff}1\r\n00:00:01,500 --> 00:00:03,000\r\nHello\r\nthere\r\n\r\n2\r\n00:01:00,000 --> 00:01:02,250 X1:0\r\nBye\r\n";
        assert_eq!(timeline.add_srt(file), 2);
        assert_eq!(timeline.subtitles[0].text, "Hello\nthere");
        assert_eq!(timeline.subtitles[1].end_sec, 62.25);
        let written = timeline.to_srt();
        assert!(written.starts_with("1\n00:00:01,500 --> 00:00:03,000\nHello\nthere\n"));
        let mut again = Timeline::default();
        assert_eq!(again.add_srt(&written), 2);
        assert_eq!(again.add_srt("not subtitles"), 0);
    }

    #[test]
    fn muting_a_track_silences_all_its_clips() {
        let (mut timeline, _, _) = two_clips();
        assert!(!timeline.muted("video"));
        timeline.toggle_mute("video");
        assert!(timeline.muted("video"));
        assert!(!timeline.muted("audio-vo"));
        timeline.toggle_mute("video");
        assert!(!timeline.muted("video"));
    }

    #[test]
    fn the_saved_shape_matches_the_original() {
        let (mut line, a, _) = two_clips();
        line.trim(&a, false, 1.);
        let value = serde_json::to_value(&line).unwrap();
        assert_eq!(value["aspectRatio"], "16:9");
        assert_eq!(value["clips"][0]["assetPath"], "a.mp4");
        assert_eq!(value["clips"][0]["trimStartSec"], 1.);
        assert!(value["clips"][1].get("trimStartSec").is_none());
    }

    #[test]
    fn edges_snap_to_the_beat_of_the_music() {
        let mut line = Timeline::default();
        let video = line.add("v", "v.mp4", "video", Some(4.));
        let music = line.add("m", "m.mp3", "audio", Some(10.));
        line.clips[1].track = "audio-bgm".to_owned();
        line.clips[1].start_sec = 1.;
        let beats = HashMap::from([("m.mp3".to_owned(), vec![0.5, 1.5, 2.5, 30.])]);
        let points = line.beat_times(&beats, Some(&video));
        assert_eq!(points, [1.5, 2.5, 3.5]);
        assert!(line.beat_times(&beats, Some(&music)).is_empty());

        line.drag(&video, Grip::End, -1.4, 0.2, &points);
        assert_eq!(line.clip(&video).unwrap().end(), 2.5);
        line.drag(&video, Grip::Start, 1.4, 0.2, &points);
        let clip = line.clip(&video).unwrap();
        assert_eq!((clip.start_sec, clip.end()), (1.5, 2.5));
    }
}
