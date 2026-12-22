//! The beat of a music track, so clip edges can be cut to it. Assumes one
//! steady tempo, and finds nothing where no pulse stands out.

use std::{path::Path, process::Stdio};

use anyhow::{Context as _, Result, ensure};

use crate::thumbs::ffmpeg;

const RATE: u32 = 11_025;
/// Samples in one step of the onset envelope, about 10 ms.
const HOP: usize = 110;
const SLOWEST_BPM: f64 = 60.;
const FASTEST_BPM: f64 = 180.;
/// Fewer beats than this are not enough to call a pulse.
const FEWEST: f64 = 8.;
/// How much stronger than average the onsets on the beat must be.
const CLEAR: f64 = 3.;

#[derive(Clone, Debug, PartialEq)]
pub struct Beats {
    pub bpm: f64,
    /// Seconds into the file.
    pub times: Vec<f64>,
}

/// Reads the beat of an audio file.
pub fn read(path: &Path) -> Result<Option<Beats>> {
    let output = ffmpeg()
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-vn", "-ac", "1", "-ar", &RATE.to_string()])
        .args(["-f", "s16le", "pipe:1"])
        .stdout(Stdio::piped())
        .output()
        .context("FFmpeg is needed to find the beat")?;
    ensure!(output.status.success(), "FFmpeg could not read the music");
    let samples: Vec<f32> = output
        .stdout
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.)
        .collect();
    Ok(detect(&samples))
}

/// How sharply the sound rises at each step, above what is around it.
fn onsets(samples: &[f32]) -> Vec<f64> {
    let mut before = 0.;
    let mut levels = None;
    let rises: Vec<f64> = samples
        .as_chunks::<HOP>()
        .0
        .iter()
        .map(|step| {
            let (mut all, mut high) = (0., 0.);
            for &sample in step {
                let sample = f64::from(sample);
                all += sample * sample;
                // The difference of neighbors keeps the attacks of drums.
                high += (sample - before) * (sample - before);
                before = sample;
            }
            let loud = |power: f64| (1. + 1000. * (power / HOP as f64).sqrt()).ln();
            let now = (loud(all), loud(high));
            // The first step has nothing to rise from.
            let rise = levels.map_or(0., |levels: (f64, f64)| {
                (now.0 - levels.0).max(0.) + (now.1 - levels.1).max(0.)
            });
            levels = Some(now);
            rise
        })
        .collect();
    let peaks: Vec<f64> = (0..rises.len())
        .map(|i| {
            let near = &rises[i.saturating_sub(25)..(i + 26).min(rises.len())];
            (rises[i] - near.iter().sum::<f64>() / near.len() as f64).max(0.)
        })
        .collect();
    // A little width, so that a beat between two steps still counts.
    (0..peaks.len())
        .map(|i| {
            let side = |j: Option<usize>| j.and_then(|j| peaks.get(j)).copied().unwrap_or(0.);
            0.5 * side(i.checked_sub(1)) + peaks[i] + 0.5 * side(Some(i + 1))
        })
        .collect()
}

/// The mean onset on a grid of `period` steps starting at `phase`.
fn on_grid(onsets: &[f64], period: f64, phase: f64) -> f64 {
    let (mut sum, mut count) = (0., 0.);
    let mut at = phase;
    while let Some(onset) = onsets.get(at.round() as usize) {
        sum += onset;
        count += 1.;
        at += period;
    }
    sum / f64::max(count, 1.)
}

pub fn detect(samples: &[f32]) -> Option<Beats> {
    let steps_per_second = f64::from(RATE) / HOP as f64;
    let onsets = onsets(samples);
    let steps = |bpm: f64| steps_per_second * 60. / bpm;
    let (shortest, longest) = (steps(FASTEST_BPM) as usize, steps(SLOWEST_BPM) as usize);
    if (onsets.len() as f64) < longest as f64 * FEWEST / 2. {
        return None;
    }
    let mean = onsets.iter().sum::<f64>() / onsets.len() as f64;
    if mean <= 1e-6 {
        return None;
    }

    // The lag at which the track best repeats itself, leaning towards 120 BPM
    // where half or double would fit as well.
    let repeats = |lag: usize| {
        let pairs = onsets.iter().zip(&onsets[lag..]);
        let sum: f64 = pairs.map(|(a, b)| a * b).sum();
        let octaves = (steps_per_second * 60. / lag as f64 / 120.).log2();
        sum / (onsets.len() - lag) as f64 * (-0.5 * octaves * octaves).exp()
    };
    let lag = (shortest..=longest).max_by(|&a, &b| repeats(a).total_cmp(&repeats(b)))?;

    // A whole number of steps drifts over a song, so look between them.
    let mut best = (0., lag as f64, 0.);
    for fraction in -100..=100 {
        let period = lag as f64 + f64::from(fraction) / 100.;
        for phase in 0..period as usize {
            let score = on_grid(&onsets, period, phase as f64);
            if score > best.0 {
                best = (score, period, phase as f64);
            }
        }
    }
    let (score, period, phase) = best;
    let count = ((onsets.len() as f64 - phase) / period).ceil();
    if score < CLEAR * mean || count < FEWEST {
        return None;
    }
    Some(Beats {
        bpm: steps_per_second * 60. / period,
        times: (0..count as usize)
            .map(|beat| (phase + beat as f64 * period) / steps_per_second)
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic noise between -1 and 1.
    fn noise() -> impl FnMut() -> f32 {
        let mut state = 0x2545_f491_u32;
        move || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state as f32 / u32::MAX as f32) * 2. - 1.
        }
    }

    /// A short burst every `every` seconds from `first`, over a quiet hiss.
    fn clicks(seconds: f64, first: f64, every: f64) -> Vec<f32> {
        let mut random = noise();
        (0..(seconds * f64::from(RATE)) as usize)
            .map(|i| {
                let t = i as f64 / f64::from(RATE) - first;
                let hit = t >= 0. && t % every < 0.02;
                random() * if hit { 0.8 } else { 0.002 }
            })
            .collect()
    }

    #[test]
    fn a_click_track_gives_its_beat() {
        for (first, every) in [(0.2, 0.5), (0.35, 60. / 97.)] {
            let beats = detect(&clicks(30., first, every)).expect("no beat");
            assert!((beats.bpm - 60. / every).abs() < 0.5, "{}", beats.bpm);
            for time in beats.times {
                let off = (time - first).rem_euclid(every);
                assert!(off.min(every - off) < 0.03, "{time}");
            }
        }
    }

    #[test]
    fn drums_are_found_under_a_held_chord() {
        let mut random = noise();
        let music: Vec<f32> = clicks(30., 0.1, 0.5)
            .into_iter()
            .enumerate()
            .map(|(i, click)| {
                let t = i as f32 / RATE as f32;
                let chord = (t * 1382.).sin() + (t * 1742.).sin() + (t * 2073.).sin();
                click * 0.5 + chord * 0.08 + random() * 0.02
            })
            .collect();
        let beats = detect(&music).expect("no beat");
        assert!((beats.bpm - 120.).abs() < 0.5, "{}", beats.bpm);
    }

    #[test]
    fn noise_and_silence_have_no_beat() {
        let mut random = noise();
        for seconds in [6, 30] {
            let hiss: Vec<f32> = (0..seconds * RATE).map(|_| random() * 0.5).collect();
            assert_eq!(detect(&hiss), None);
        }
        assert_eq!(detect(&vec![0.; 10 * RATE as usize]), None);
    }
}
