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
            "auto" => Ok(auto_select(input, target_is_foreground)),
            "background" | "ghost" => Ok(ExecutionMode::Background),
            "foreground" | "interactive" => Ok(ExecutionMode::Foreground),
            "vision" | "see" | "find" => Ok(ExecutionMode::Vision),
            "point" | "guide" => Ok(ExecutionMode::Point),
            other => Err(format!(
                "unknown --mode {other}; choose auto, background, foreground, vision, or point"
            )),
        };
    }
    Ok(auto_select(input, target_is_foreground))
}

fn auto_select(input: &str, target_is_foreground: Option<bool>) -> ExecutionMode {
    let lower = input.trim().to_lowercase();
    if lower.starts_with("point:")
        || lower.starts_with("point to ")
        || lower.starts_with("highlight ")
        || lower.starts_with("where is the ")
    {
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
        "what is on screen",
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
            select_mode(None, "point to the save button", Some(true)),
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
            select_mode(Some("ghost"), "type hello world", Some(true)),
            Ok(ExecutionMode::Background)
        );
        assert!(select_mode(Some("warp"), "type hello", None).is_err());
    }
}
