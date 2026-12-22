//! Builds a set from a sentence: a place, posed actors, cameras and lighting,
//! picked by keywords as the original does.

use serde_json::{Value, json};

use crate::{
    edits::new_id,
    stage::{Actor, COLORS, Camera, Prop, Stage, Vec3},
};

const HALF_TURN: f64 = std::f64::consts::PI;

fn has(text: &str, words: &[&str]) -> bool {
    words.iter().any(|word| text.contains(word))
}

fn prop(label: &str, kind: &str, position: Vec3, turn: f64, scale: Vec3, color: &str) -> Prop {
    Prop {
        id: new_id("prop"),
        label: label.to_owned(),
        kind: kind.to_owned(),
        position,
        rotation: [0., turn as f32, 0.],
        scale,
        color: color.to_owned(),
        ..Prop::default()
    }
}

struct Place {
    lighting: &'static str,
    preset: &'static str,
    props: Vec<Prop>,
}

fn place(text: &str) -> Place {
    const ONE: Vec3 = [1., 1., 1.];
    let quarter = HALF_TURN / 2.;
    if has(
        text,
        &[
            "cyber",
            "neon",
            "street",
            "đường phố",
            "hẻm",
            "đêm mưa",
            "alley",
            "rain",
        ],
    ) {
        let pillar = [0.8, 1.2, 0.8];
        return Place {
            lighting: "cyber",
            preset: "cyber-street-lamp",
            props: vec![
                prop(
                    "Street Floor",
                    "floor",
                    [0.; 3],
                    0.,
                    [1.3, 1., 1.1],
                    "#1e293b",
                ),
                prop(
                    "Neon Pillar A",
                    "pillar",
                    [-2.6, 0., -2.],
                    0.,
                    pillar,
                    "#0ea5e9",
                ),
                prop(
                    "Neon Pillar B",
                    "pillar",
                    [2.6, 0., -2.],
                    0.,
                    pillar,
                    "#fb7185",
                ),
                prop(
                    "Alley Wall",
                    "wall",
                    [0., 0., -3.2],
                    0.,
                    [1.5, 1.1, 1.],
                    "#334155",
                ),
            ],
        };
    }
    if has(
        text,
        &[
            "pavilion",
            "ancient",
            "cổ trang",
            "đình đài",
            "võ hiệp",
            "tiên hiệp",
            "palace",
            "cung điện",
            "temple",
            "ngôi chùa",
            "giang hồ",
        ],
    ) {
        let pillar = [0.9, 1., 0.9];
        return Place {
            lighting: "golden",
            preset: "tang-pavilion-base",
            props: vec![
                prop(
                    "Stone Terrace",
                    "floor",
                    [0.; 3],
                    0.,
                    [1.2, 1., 1.2],
                    "#78716c",
                ),
                prop(
                    "Pavilion Pillar L",
                    "pillar",
                    [-1.8, 0., -1.6],
                    0.,
                    pillar,
                    "#991b1b",
                ),
                prop(
                    "Pavilion Pillar R",
                    "pillar",
                    [1.8, 0., -1.6],
                    0.,
                    pillar,
                    "#991b1b",
                ),
                prop(
                    "Stone Stairs",
                    "stairs",
                    [0., 0., -2.6],
                    0.,
                    [1.3, 0.8, 0.8],
                    "#a8a29e",
                ),
                prop(
                    "Pavilion Arch",
                    "arch",
                    [0., 0., -1.8],
                    0.,
                    [1.25, 1., 1.],
                    "#78716c",
                ),
            ],
        };
    }
    if has(
        text,
        &[
            "scifi",
            "sci-fi",
            "khoa học viễn tưởng",
            "airlock",
            "cửa khoang",
            "spaceship",
            "phi thuyền",
            "lab",
            "thí nghiệm",
            "khoang máy",
            "corridor",
        ],
    ) {
        return Place {
            lighting: "cyber",
            preset: "scifi-airlock-door",
            props: vec![
                prop(
                    "Deck Floor",
                    "floor",
                    [0.; 3],
                    0.,
                    [1.2, 1., 1.2],
                    "#334155",
                ),
                prop(
                    "Airlock Arch",
                    "arch",
                    [0., 0., -2.1],
                    0.,
                    [1.2, 1., 1.2],
                    "#64748b",
                ),
                prop(
                    "Control Console",
                    "desk",
                    [-1.6, 0., -0.8],
                    0.4,
                    [0.85, 1.15, 0.8],
                    "#475569",
                ),
                prop(
                    "Bulkhead Wall",
                    "wall",
                    [0., 0., -3.1],
                    0.,
                    [1.4, 1.05, 1.],
                    "#475569",
                ),
            ],
        };
    }
    let interior = has(
        text,
        &[
            "interior",
            "room",
            "trong nhà",
            "căn phòng",
            "office",
            "văn phòng",
            "desk",
            "bàn làm việc",
            "sofa",
            "ghế sô pha",
            "cafe",
            "cà phê",
            "phòng sách",
            "phòng họp",
        ],
    );
    Place {
        lighting: "studio",
        preset: if interior {
            "interior-stage-room"
        } else {
            "hero-prop-pedestal"
        },
        props: vec![
            prop(
                "Stage Floor",
                "floor",
                [0.; 3],
                0.,
                [1.1, 1., 1.1],
                "#475569",
            ),
            prop(
                "Back Wall",
                "wall",
                [0., 0., -2.8],
                0.,
                [1.35, 1., 1.],
                "#64748b",
            ),
            prop("Studio Desk", "desk", [0.; 3], 0., [1.1, 1., 1.], "#78716c"),
            prop(
                "Chair A",
                "chair",
                [-0.95, 0., 0.25],
                quarter,
                ONE,
                "#57534e",
            ),
            prop(
                "Chair B",
                "chair",
                [0.95, 0., -0.25],
                -quarter,
                ONE,
                "#57534e",
            ),
        ],
    }
}

/// Where each actor stands and faces, and the pose taken, for a kind of shot.
fn formation(name: &str, index: usize) -> (Vec3, f64, Option<&'static str>) {
    let pi = HALF_TURN;
    let slots: [(Vec3, f64, &str); 3] = match name {
        "chase" => [
            ([-1.45, 0., 0.4], 0.22, "run"),
            ([0.95, 0., -0.15], 0.22, "run"),
            ([-2.4, 0., 0.65], 0.25, "action"),
        ],
        "standoff" => [
            ([-1.55, 0., 0.], 0., "action"),
            ([1.55, 0., 0.], pi, "action"),
            ([0., 0., -1.6], -pi / 2., "idle"),
        ],
        "trio" => [
            ([-1.1, 0., 0.65], 0.55, "dialogue"),
            ([1.1, 0., 0.65], pi - 0.55, "dialogue"),
            ([0., 0., -1.1], -pi / 2., "point"),
        ],
        _ => [
            ([-0.85, 0., 0.28], 0.35, "dialogue"),
            ([0.85, 0., -0.28], -2.75, "dialogue"),
            ([0.1, 0., -1.2], -1.5, "idle"),
        ],
    };
    let (position, turn, pose) = slots[index.min(2)];
    (position, turn, Some(pose))
}

fn actors(text: &str) -> Vec<Actor> {
    let one = has(
        text,
        &[
            "solo",
            "single",
            "1 person",
            "1person",
            "1 character",
            "1character",
            "một người",
            "đơn độc",
            "1 người",
        ],
    );
    let three = has(
        text,
        &[
            "trio",
            "three",
            "3 person",
            "3person",
            "3 character",
            "3character",
            "ba người",
            "3 người",
            "vây quanh",
        ],
    );
    let count = if three {
        3
    } else if one {
        1
    } else {
        2
    };
    let sit = has(
        text,
        &[
            "sit",
            "ngồi",
            "đàm phán",
            "bàn ăn",
            "cà phê",
            "office",
            "desk",
        ],
    );
    let chase = has(text, &["chase", "rượt đuổi", "đuổi theo", "run", "bỏ chạy"]);
    let standoff = has(
        text,
        &[
            "standoff",
            "đối đầu",
            "quyết đấu",
            "fight",
            "đánh nhau",
            "action",
            "giao đấu",
        ],
    );
    let crouch = has(text, &["crouch", "khom người", "mai phục", "ẩn nấp"]);
    let shot = if three {
        "trio"
    } else if chase {
        "chase"
    } else if standoff {
        "standoff"
    } else {
        "dialogue"
    };
    (0..count)
        .map(|index| {
            let (mut position, turn, mut pose) = formation(shot, index);
            if sit {
                position = [[-0.9, 0., 0.25], [0.9, 0., -0.25], [0., 0., -1.05]][index];
                pose = Some("sit");
            } else if crouch {
                pose = Some("crouch");
            }
            let mut actor = Actor {
                id: new_id("actor"),
                label: format!("Actor {}", ["A", "B", "C"][index]),
                color: COLORS[index % COLORS.len()].to_owned(),
                position,
                rotation_y: turn as f32,
                pose_preset: pose.map(str::to_owned),
                ..Actor::default()
            };
            let height = if index == 0 { 1.74 } else { 1.7 };
            actor.rest.insert("height".into(), json!(height));
            actor.rest.insert("rotation".into(), json!([0., turn, 0.]));
            actor
        })
        .collect()
}

/// The vertical field of view of a lens of this focal length, in degrees.
fn field_of_view(focal: f64) -> f32 {
    let degrees = 2. * (24. / (2. * focal)).atan() * 180. / HALF_TURN;
    ((degrees.clamp(10., 110.) * 10.).round() / 10.) as f32
}

fn cameras(text: &str) -> Vec<Camera> {
    let shot = |id: &str, label: &str, position: Vec3, target: Vec3, focal: u32, preset: &str| {
        let mut camera = Camera {
            id: id.to_owned(),
            label: label.to_owned(),
            position,
            target,
            fov: Some(field_of_view(f64::from(focal))),
            ..Camera::default()
        };
        let extra: [(&str, Value); 3] = [
            ("focalLengthMm", json!(focal)),
            ("aspectRatio", json!("16:9")),
            ("shotPreset", json!(preset)),
        ];
        camera
            .rest
            .extend(extra.map(|(key, value)| (key.to_owned(), value)));
        camera
    };
    let top = has(
        text,
        &["topdown", "top-down", "từ trên cao", "nhìn từ trên", "bird"],
    );
    vec![
        shot(
            "cam-1",
            "Cam 1 Wide",
            [3.8, 2.2, 4.2],
            [0., 1., 0.],
            24,
            "ws",
        ),
        shot(
            "cam-2",
            "Cam 2 OTS",
            [-1.8, 1.55, 2.1],
            [0.6, 1.25, -0.2],
            50,
            "std",
        ),
        if top {
            shot(
                "cam-3",
                "Cam 3 Top",
                [0.1, 5.4, 1.4],
                [0., 0.4, 0.],
                24,
                "ws",
            )
        } else {
            shot(
                "cam-3",
                "Cam 3 Low",
                [1.5, 0.45, 2.4],
                [0., 1.45, 0.],
                35,
                "ms",
            )
        },
        shot(
            "cam-4",
            "Cam 4 Close",
            [-0.2, 1.5, 1.85],
            [-0.65, 1.38, 0.25],
            85,
            "cu",
        ),
    ]
}

/// Replaces the set, the actors and the cameras with what `prompt` describes.
pub fn build(stage: &mut Stage, prompt: &str) {
    let text = prompt.trim().to_lowercase();
    let mut set = place(&text);
    // Words about the time of day override the place's own light.
    if has(
        &text,
        &["sunset", "golden", "hoàng hôn", "chiều tà", "nắng ấm"],
    ) {
        set.lighting = "golden";
    } else if has(
        &text,
        &[
            "night",
            "moon",
            "đêm trăng",
            "ban đêm",
            "tối tăm",
            "neon",
            "cyber",
        ],
    ) {
        set.lighting = "cyber";
    } else if has(&text, &["studio", "phim trường", "sáng sủa", "ban ngày"]) {
        set.lighting = "studio";
    }
    stage.props = set.props;
    stage.actors = actors(&text);
    stage.cameras = cameras(&text);
    stage.active_camera_id = Some("cam-1".into());
    stage.start_camera_id = Some("cam-1".into());
    stage.end_camera_id = Some("cam-2".into());
    for (key, value) in [
        ("scenePrompt", prompt.trim()),
        ("lightingPreset", set.lighting),
        ("presetId", set.preset),
    ] {
        stage.rest.insert(key.into(), json!(value));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numbers agree to what a 32-bit float keeps.
    fn same(ours: &Value, theirs: &Value, at: &str) {
        match (ours, theirs) {
            (Value::Number(a), Value::Number(b)) => {
                let (a, b) = (a.as_f64().unwrap_or(0.), b.as_f64().unwrap_or(1.));
                assert!((a - b).abs() < 1e-5, "{at}: {a} != {b}");
            }
            (Value::Array(a), Value::Array(b)) => {
                assert_eq!(a.len(), b.len(), "{at}");
                for (i, (a, b)) in a.iter().zip(b).enumerate() {
                    same(a, b, &format!("{at}[{i}]"));
                }
            }
            (Value::Object(a), Value::Object(b)) => {
                for (key, value) in b {
                    let ours = a.get(key).unwrap_or(&Value::Null);
                    same(ours, value, &format!("{at}.{key}"));
                }
            }
            _ => assert_eq!(ours, theirs, "{at}"),
        }
    }

    /// The cases were recorded from the original's `buildSceneFromPrompt`.
    #[test]
    fn scenes_match_the_original() -> anyhow::Result<()> {
        let cases: Vec<Value> =
            serde_json::from_str(include_str!("../tests/fixtures/scenes.json"))?;
        for case in cases {
            let prompt = case["prompt"].as_str().unwrap_or_default();
            let mut stage = Stage::default();
            build(&mut stage, prompt);
            same(&stage.rest["lightingPreset"], &case["lighting"], prompt);
            same(&stage.rest["presetId"], &case["preset"], prompt);
            let ours = serde_json::to_value(&stage)?;
            for key in ["props", "actors", "cameras"] {
                let mut list = ours[key].clone();
                // The recording leaves out the ids of actors and props.
                if key != "cameras" {
                    for item in list.as_array_mut().into_iter().flatten() {
                        item.as_object_mut().map(|item| item.remove("id"));
                    }
                }
                same(&list, &case[key], &format!("{prompt}: {key}"));
            }
        }
        Ok(())
    }
}
