//! The artwork in the repository, shown where the original app shows it.

use std::path::{Path, PathBuf};

fn repo(path: &str) -> Option<PathBuf> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path);
    path.is_file().then_some(path)
}

/// A wide still, such as `neon-rain`.
pub fn still(name: &str) -> Option<PathBuf> {
    repo(&format!("rust/desktop/assets/stills/{name}.webp"))
}

/// The poster of a ready-made canvas.
pub fn canvas_template(id: &str) -> Option<PathBuf> {
    still(match id {
        "tpl-short-drama-9x16" => "neon-rain",
        "tpl-comic-changan-16x9" => "cyber-changan",
        "tpl-digital-human-lipsync" => "digital-lipsync",
        _ => return None,
    })
}

/// The backdrop of an interactive film template.
pub fn story_template(id: &str) -> Option<PathBuf> {
    let name = match id {
        "midnight-station" => "midnight-station",
        "palace-reborn-vertical" => "palace-reborn",
        "neon-rain-drama" => "neon-rain",
        "fork-road" => "game-fantasy-fork",
        "quiz-gauntlet" => "game-cyber-boss",
        "personality-test" => "game-anime-mystery",
        "unboxing-showcase" => "game-pixel-dungeon",
        _ => return None,
    };
    still(&format!("ig-{name}"))
}

pub fn skill(id: &str) -> Option<PathBuf> {
    // Ids come from the server; only a plain name may become part of a path.
    let plain = id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    plain
        .then(|| repo(&format!("skills/{id}/assets/cover.webp")))
        .flatten()
}

/// The mark of a built-in provider. One the user added has none, so that it is
/// never mistaken for a service it only shares a name with.
pub fn provider(id: &str) -> Option<PathBuf> {
    let file = match id {
        "opendesign-account" => "opendesign.svg",
        "atlascloud" => "atlascloud.svg",
        "magnific" => "magnific.png",
        "elevenlabs" => "elevenlabs.svg",
        "chatgpt" | "openai" => "openai.svg",
        "claude-code" => "claudecode.svg",
        "codex" => "codex.svg",
        "runway_upscale" => "runway.svg",
        "fal" => "fal.svg",
        "wavespeed" => "wavespeed.svg",
        "openrouter" => "openrouter.svg",
        "new-api" => "newapi.svg",
        "gemini" => "gemini.svg",
        "deepseek" => "deepseek.svg",
        "comfyui" => "comfyui.svg",
        "local-minimax-h3" => "minimax.svg",
        _ => return None,
    };
    repo(&format!("rust/desktop/assets/providers/{file}"))
}

/// A stand-in cover for a project with no pictures yet.
pub fn project(index: usize) -> Option<PathBuf> {
    still(["project-studio", "project-film", "project-storyboard"][index % 3])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_named_picture_is_in_the_repository() {
        for id in [
            "tpl-short-drama-9x16",
            "tpl-comic-changan-16x9",
            "tpl-digital-human-lipsync",
        ] {
            assert!(canvas_template(id).is_some(), "{id}");
        }
        for id in [
            "midnight-station",
            "palace-reborn-vertical",
            "neon-rain-drama",
            "fork-road",
            "quiz-gauntlet",
            "personality-test",
            "unboxing-showcase",
        ] {
            assert!(story_template(id).is_some(), "{id}");
        }
        for id in [
            "opendesign-account",
            "atlascloud",
            "magnific",
            "elevenlabs",
            "chatgpt",
            "openai",
            "claude-code",
            "codex",
            "runway_upscale",
            "fal",
            "wavespeed",
            "openrouter",
            "new-api",
            "gemini",
            "deepseek",
            "comfyui",
            "local-minimax-h3",
        ] {
            assert!(provider(id).is_some(), "{id}");
        }
        assert!(provider("openai-compatible").is_none());
        assert!((0..3).all(|index| project(index).is_some()));
        assert!(skill("cinematic-shot-designer").is_some());
        assert!(skill("../secrets").is_none());
    }
}
