//! The play engine against steps recorded from the original's
//! `stepPlaySession` on the same story.

use rustyvision::story::{Play, Story, Waiting};
use serde_json::Value;

fn status(play: &Play) -> &'static str {
    match play.waiting {
        Waiting::Clip => "playing",
        Waiting::Choice => "awaiting_choice",
        Waiting::Qte(_) => "awaiting_qte",
        Waiting::Ended => "ended",
    }
}

#[test]
fn every_step_matches_the_original() -> anyhow::Result<()> {
    let recorded: Value = serde_json::from_str(include_str!("fixtures/play.json"))?;
    let story: Story = serde_json::from_value(recorded["story"].clone())?;
    for (run, steps) in recorded["runs"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        let mut play = Play::start(&story);
        for (index, step) in steps.as_array().into_iter().flatten().enumerate() {
            match step["do"].as_str() {
                Some("time") => {
                    // The original leaves a clip paused on a hotspot when time moves on.
                    play.resume_if_held();
                    play.advance(&story, step["timeMs"].as_f64().unwrap_or(0.), false);
                }
                Some("end") => {
                    play.resume_if_held();
                    let end = story
                        .node(&play.node_id)
                        .map_or(0., |n| n.media.duration_ms);
                    play.advance(&story, end, true);
                }
                Some("hotspot") => play.click_hotspot(&story),
                Some("qte") => play.answer_qte(&story, step["success"] == true),
                Some("choose") => play.choose(&story, step["id"].as_str().unwrap_or_default()),
                _ => play.timeout(&story),
            }
            let at = format!("run {run}, step {index}: {step}");
            assert_eq!(
                play.node_id,
                step["node"].as_str().unwrap_or_default(),
                "{at}"
            );
            assert_eq!(
                status(&play),
                step["status"].as_str().unwrap_or_default(),
                "{at}"
            );
            assert_eq!(
                play.variables["score"].as_f64(),
                step["score"].as_f64(),
                "{at}"
            );
        }
    }
    Ok(())
}
