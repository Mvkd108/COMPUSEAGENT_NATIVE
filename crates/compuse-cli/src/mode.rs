#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExecutionMode {
    Background,
    Foreground,
    Vision,
    Point,
}

#[cfg(windows)]
impl ExecutionMode {
    #[cfg(windows)]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Background => "background",
            Self::Foreground => "foreground",
            Self::Vision => "vision",
            Self::Point => "point",
        }
    }
}

pub fn select_mode(
    explicit: Option<&str>,
    input: &str,
    target_is_foreground: Option<bool>,
) -> Result<ExecutionMode, String> {
    if let Some(raw) = explicit {
        return match raw.trim().to_lowercase().as_str() {
            "auto" | "dynamic" => Ok(auto_select(input, target_is_foreground)),
            "background" | "ghost" => Ok(ExecutionMode::Background),
            "foreground" | "interactive" | "takeover" => Ok(ExecutionMode::Foreground),
            "vision" | "see" | "find" => Ok(ExecutionMode::Vision),
            "point" | "guide" => Ok(ExecutionMode::Point),
            other => Err(format!(
                "unknown --mode {other}; choose dynamic, auto, background, foreground, vision, or point"
            )),
        };
    }
    Ok(auto_select(input, target_is_foreground))
}

fn auto_select(input: &str, target_is_foreground: Option<bool>) -> ExecutionMode {
    let lower = input.trim().to_lowercase();
    if is_takeover_intent(&lower) {
        return ExecutionMode::Foreground;
    }
    if is_ghost_intent(&lower) {
        return ExecutionMode::Background;
    }
    if is_point_intent(&lower) {
        return ExecutionMode::Point;
    }
    if lower.starts_with('?')
        || lower.starts_with("see:")
        || lower.starts_with("find:")
        || is_visual_media_intent(&lower)
    {
        return ExecutionMode::Vision;
    }
    if target_is_foreground == Some(false) {
        return ExecutionMode::Background;
    }
    ExecutionMode::Foreground
}

fn is_takeover_intent(lower: &str) -> bool {
    const TAKEOVER_PHRASES: [&str; 12] = [
        "take over",
        "takeover",
        "take control",
        "you drive",
        "control my mouse",
        "use my mouse",
        "with my cursor",
        "with my mouse",
        "drag ",
        "grab the mouse",
        "do it for me",
        "handle it on screen",
    ];
    TAKEOVER_PHRASES.iter().any(|phrase| lower.contains(phrase))
}

fn is_ghost_intent(lower: &str) -> bool {
    const GHOST_PHRASES: [&str; 9] = [
        "in the background",
        "behind the scenes",
        "without taking my mouse",
        "don't touch my mouse",
        "dont touch my mouse",
        "keep my mouse",
        "hands off my mouse",
        "ghost mode",
        "silently ",
    ];
    GHOST_PHRASES.iter().any(|phrase| lower.contains(phrase))
}

fn is_point_intent(lower: &str) -> bool {
    lower.starts_with("point:")
        || lower.starts_with("point to ")
        || lower.starts_with("point at ")
        || lower.starts_with("highlight ")
        || lower.starts_with("where is ")
        || lower.contains("show me where")
}

fn is_visual_media_intent(lower: &str) -> bool {
    let visual_verbs = [
        "what anime",
        "which anime",
        "find this anime",
        "find this episode",
        "find the episode",
        "what episode",
        "which episode",
        "what is on my screen",
        "what's on my screen",
        "whats on my screen",
        "what is on screen",
        "look at my screen",
        "read this screen",
        "identify this scene",
        "what movie is this",
        "what show is this",
    ];
    visual_verbs.iter().any(|phrase| lower.contains(phrase))
}

#[cfg(test)]
mod tests {
    use super::{ExecutionMode, select_mode};

    #[test]
    fn auto_mode_routes_by_intent_and_window_focus() {
        assert_eq!(
            select_mode(None, "find this anime episode and play it", Some(true)),
            Ok(ExecutionMode::Vision)
        );
        assert_eq!(
            select_mode(None, "what's on my screen right now", Some(true)),
            Ok(ExecutionMode::Vision)
        );
        assert_eq!(
            select_mode(None, "show me where the export button is", Some(true)),
            Ok(ExecutionMode::Point)
        );
        assert_eq!(
            select_mode(None, "type hello world", Some(false)),
            Ok(ExecutionMode::Background)
        );
        assert_eq!(
            select_mode(None, "type hello world", Some(true)),
            Ok(ExecutionMode::Foreground)
        );
        assert_eq!(
            select_mode(
                Some("dynamic"),
                "take over and fill out the form",
                Some(false)
            ),
            Ok(ExecutionMode::Foreground)
        );
        assert_eq!(
            select_mode(
                Some("dynamic"),
                "don't touch my mouse, save the file in notepad",
                Some(true)
            ),
            Ok(ExecutionMode::Background)
        );
        assert_eq!(
            select_mode(Some("ghost"), "type hello world", Some(true)),
            Ok(ExecutionMode::Background)
        );
        assert!(select_mode(Some("warp"), "type hello", None).is_err());
    }
}
