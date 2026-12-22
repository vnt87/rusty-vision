//! How a decision is staged over the picture: buttons, hotspots, a prop to
//! drag, or a character to walk. Positions are percents of the stage, with the
//! original's defaults (`resolveBranchInteraction`).

use serde_json::Value;

use crate::story::{Node, Story};

pub const MODES: [(&str, &str); 4] = [
    ("drama_buttons", "Buttons"),
    ("character_walk", "Walk"),
    ("prop_drag", "Drag a prop"),
    ("scene_hotspots", "Hotspots"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub choice_id: String,
    pub x: f64,
    pub y: f64,
    pub radius: f64,
    pub hint: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Staging {
    pub mode: String,
    pub prompt: Option<String>,
    pub zones: Vec<Zone>,
    /// Where a dragged prop is dropped.
    pub target: (f64, f64),
    pub target_label: Option<String>,
    /// Where the character starts, and its speed in percents a second.
    pub start: (f64, f64),
    pub speed: f64,
    pub name: Option<String>,
    /// How long to stand in a zone to take it.
    pub dwell_ms: f64,
    /// Whether plain buttons are offered too.
    pub buttons: bool,
}

/// Where the choices sit when the story does not say.
fn place(index: usize, count: usize) -> (f64, f64) {
    let fixed: &[(f64, f64)] = match count {
        1 => &[(50., 44.)],
        2 => &[(24., 52.), (76., 52.)],
        3 => &[(20., 56.), (50., 38.), (80., 56.)],
        4 => &[(24., 32.), (76., 32.), (24., 66.), (76., 66.)],
        _ => &[],
    };
    if let Some(&at) = fixed.get(index) {
        return at;
    }
    let columns = (count as f64).sqrt().ceil().max(2.);
    let rows = (count as f64 / columns).ceil().max(2.);
    let column = index as f64 % columns;
    let row = (index as f64 / columns).floor();
    (
        15. + column * 70. / (columns - 1.),
        24. + row * 40. / (rows - 1.),
    )
}

pub fn of(story: &Story, node: &Node) -> Staging {
    let config = node.rest.get("branchInteraction").unwrap_or(&Value::Null);
    let text = |value: &Value| value.as_str().map(str::to_owned);
    let number = |value: &Value, or: f64| value.as_f64().unwrap_or(or);
    let zones = node
        .choices
        .iter()
        .enumerate()
        .map(|(index, choice)| {
            let set = config["zones"]
                .as_array()
                .and_then(|zones| zones.iter().find(|z| z["choiceId"] == choice.id.as_str()))
                .unwrap_or(&Value::Null);
            let (x, y) = place(index, node.choices.len());
            Zone {
                choice_id: choice.id.clone(),
                x: number(&set["xPct"], x).clamp(0., 100.),
                y: number(&set["yPct"], y).clamp(0., 100.),
                radius: number(&set["radiusPct"], 11.),
                hint: text(&set["hint"]),
            }
        })
        .collect();
    let actor = &config["actor"];
    let target = &config["dropTarget"];
    Staging {
        mode: text(&config["mode"])
            .or_else(|| story.rest.get("defaultBranchMode").and_then(text))
            .unwrap_or_else(|| "drama_buttons".into()),
        prompt: text(&config["promptText"]),
        zones,
        target: (number(&target["xPct"], 50.), number(&target["yPct"], 44.)),
        target_label: text(&target["label"]),
        start: (number(&actor["startX"], 50.), number(&actor["startY"], 78.)),
        speed: number(&actor["speedPctPerSec"], 38.),
        name: text(&actor["name"]),
        dwell_ms: number(&config["confirmDwellMs"], 650.).clamp(150., 3000.),
        buttons: config["allowButtonFallback"].as_bool().unwrap_or(true),
    }
}

/// The character on the stage.
#[derive(Clone, Debug, Default)]
pub struct Walker {
    pub x: f64,
    pub y: f64,
    /// Where a click asked it to go.
    pub target: Option<(f64, f64)>,
    /// The zone stood in, and how much of the wait is done.
    pub waiting: Option<(usize, f64)>,
}

impl Walker {
    pub fn new(staging: &Staging) -> Self {
        Self {
            x: staging.start.0,
            y: staging.start.1,
            ..Self::default()
        }
    }

    /// Moves for `elapsed_ms` by the held direction, or towards the target.
    /// `open` says which zones can be taken. Returns the zone just taken.
    pub fn step(
        &mut self,
        staging: &Staging,
        open: &[bool],
        direction: (f64, f64),
        elapsed_ms: f64,
    ) -> Option<usize> {
        let stride = staging.speed * elapsed_ms / 1000.;
        let (mut dx, mut dy, mut step) = (direction.0, direction.1, stride);
        if (dx, dy) == (0., 0.) {
            match self.target {
                Some((x, y)) => {
                    (dx, dy) = (x - self.x, y - self.y);
                    step = stride.min(dx.hypot(dy));
                    if step < stride {
                        self.target = None;
                    }
                }
                None => step = 0.,
            }
        } else {
            self.target = None;
        }
        let length = dx.hypot(dy);
        if length > 0. {
            self.x = (self.x + step * dx / length).clamp(0., 100.);
            self.y = (self.y + step * dy / length).clamp(0., 100.);
        }
        let near = staging
            .zones
            .iter()
            .enumerate()
            .map(|(index, z)| (index, (z.x - self.x).hypot(z.y - self.y), z.radius))
            .filter(|&(_, gap, radius)| gap <= radius)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        match near {
            Some((index, ..)) if open.get(index) == Some(&true) => {
                let done = match self.waiting {
                    Some((was, done)) if was == index => done,
                    _ => 0.,
                };
                // Taken once: a full wait stays full.
                let next = (done + elapsed_ms / staging.dwell_ms).min(1.);
                self.waiting = Some((index, next));
                (next >= 1. && done < 1.).then_some(index)
            }
            _ => {
                self.waiting = None;
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn walking_into_a_zone_and_waiting_takes_it() -> anyhow::Result<()> {
        let story: Story = serde_json::from_value(json!({
            "defaultBranchMode": "character_walk",
            "nodes": [{"id": "a", "choices": [
                {"id": "l", "label": "L"}, {"id": "r", "label": "R"}
            ]}]
        }))?;
        let staging = of(&story, &story.nodes[0]);
        assert_eq!(staging.mode, "character_walk");
        assert_eq!((staging.zones[1].x, staging.zones[1].y), (76., 52.));
        let mut walker = Walker::new(&staging);
        walker.target = Some((76., 52.));
        let mut taken = Vec::new();
        for _ in 0..100 {
            taken.extend(walker.step(&staging, &[true, true], (0., 0.), 50.));
        }
        assert_eq!(taken, [1]);
        // A locked zone never fills.
        let mut walker = Walker::new(&staging);
        walker.target = Some((76., 52.));
        for _ in 0..100 {
            assert_eq!(walker.step(&staging, &[true, false], (0., 0.), 50.), None);
        }
        Ok(())
    }
}
