//! Which nodes connect, for the node kinds that take edges, in their default
//! modes. Ported by hand from `shared/canvas-port-specs.ts` and
//! `canConnectPorts`; `tests/ports.json` holds what the original answers.

/// The kinds the Add menu offers.
pub const KINDS: [&str; 5] = ["text", "image", "video", "audio", "script"];

/// The kind of model a node runs on. Script and director nodes write text.
pub fn modality(kind: &str) -> &str {
    match kind {
        "script" | "director" => "text",
        other => other,
    }
}

struct Input {
    handle: &'static str,
    channel: &'static str,
}

const fn input(handle: &'static str, channel: &'static str) -> Input {
    Input { handle, channel }
}

fn inputs(kind: &str) -> &'static [Input] {
    const TEXT: &[Input] = &[
        input("prompt", "text"),
        input("ref_image", "image"),
        input("video", "video"),
    ];
    const IMAGE: &[Input] = &[input("prompt", "text"), input("ref_image", "image")];
    const VIDEO: &[Input] = &[
        input("first_frame", "image"),
        input("ref_image", "image"),
        input("prompt", "text"),
    ];
    const AUDIO: &[Input] = &[
        input("prompt", "text"),
        input("audio", "audio"),
        input("video", "video"),
    ];
    match kind {
        "text" | "script" => TEXT,
        "director" => IMAGE,
        "image" => IMAGE,
        "video" => VIDEO,
        "audio" => AUDIO,
        _ => &[],
    }
}

fn allowed_targets(source: &str) -> &'static [&'static str] {
    match source {
        "text" | "script" => &["text", "image", "video", "audio", "script", "director"],
        "director" => &["text", "image", "video", "audio", "script"],
        "image" => &["text", "image", "video", "script", "director"],
        "video" => &["text", "video", "audio", "script"],
        "audio" => &["video", "audio"],
        _ => &[],
    }
}

/// The source and target handles for an edge, or `None` if the kinds cannot be
/// connected.
pub fn connect(source: &str, target: &str) -> Option<(String, &'static str)> {
    if !allowed_targets(source).contains(&target) {
        return None;
    }
    let channel = modality(source);
    let port = inputs(target).iter().find(|i| i.channel == channel)?;
    Some((format!("out_{channel}"), port.handle))
}

/// Whether a handle takes one edge only.
pub fn single_slot(handle: &str) -> bool {
    matches!(handle, "first_frame" | "last_frame")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_original_for_every_pair_of_kinds() {
        let expected: serde_json::Value =
            serde_json::from_str(include_str!("../tests/ports.json")).unwrap();
        let all = KINDS.into_iter().chain(["director"]);
        for source in all.clone() {
            for target in all.clone() {
                let actual = connect(source, target).map(|(from, to)| format!("{from}>{to}"));
                assert_eq!(
                    actual.as_deref(),
                    expected[format!("{source}-{target}")].as_str(),
                    "{source} to {target}"
                );
            }
        }
    }
}
