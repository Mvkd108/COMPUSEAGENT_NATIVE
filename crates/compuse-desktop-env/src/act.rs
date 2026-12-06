use compuse_agent::{BackendError, Bounds, Command, Direction, Key, KeyChord};

pub const PYAUTOGUI_PREFIX: &str = "import pyautogui, time; pyautogui.FAILSAFE = False; pyautogui.isShiftCharacter = lambda c: c.isupper() or c in '~!@#$%^&*()_+{}|:\">?'; ";

const SCROLL_CLICKS: i32 = 5;
const SETTLE: &str = "time.sleep(0.3)";

fn literal(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| "''".to_owned())
}

fn centre(bounds: Bounds) -> (i32, i32) {
    (
        bounds.x.saturating_add(bounds.width / 2),
        bounds.y.saturating_add(bounds.height / 2),
    )
}

fn key_name(key: Key) -> String {
    match key {
        Key::Letter(c) | Key::Digit(c) => c.to_string(),
        Key::Function(n) => format!("f{n}"),
        Key::Enter => "enter".to_owned(),
        Key::Tab => "tab".to_owned(),
        Key::Escape => "esc".to_owned(),
        Key::Backspace => "backspace".to_owned(),
        Key::Delete => "delete".to_owned(),
        Key::Space => "space".to_owned(),
        Key::Up => "up".to_owned(),
        Key::Down => "down".to_owned(),
        Key::Left => "left".to_owned(),
        Key::Right => "right".to_owned(),
        Key::Home => "home".to_owned(),
        Key::End => "end".to_owned(),
        Key::PageUp => "pageup".to_owned(),
        Key::PageDown => "pagedown".to_owned(),
    }
}

fn hotkey(chord: &KeyChord) -> String {
    let modifiers = chord.modifiers;
    let mut names: Vec<String> = [
        (modifiers.ctrl, "ctrl"),
        (modifiers.alt, "alt"),
        (modifiers.shift, "shift"),
        (modifiers.meta, "win"),
    ]
    .into_iter()
    .filter(|(held, _)| *held)
    .map(|(_, name)| name.to_owned())
    .collect();
    names.push(key_name(chord.key));
    let arguments: Vec<String> = names.iter().map(|name| literal(name)).collect();
    format!("pyautogui.hotkey({})", arguments.join(", "))
}

fn typeable(text: &str) -> bool {
    text.chars()
        .all(|c| c == '\n' || c == '\t' || (' '..='~').contains(&c))
}

pub fn pyautogui_code(command: &Command, target: Option<Bounds>) -> Result<String, BackendError> {
    let point = || {
        target
            .filter(|bounds| bounds.width > 0 && bounds.height > 0)
            .map(centre)
            .ok_or(BackendError::StaleElement)
    };
    let code = match command {
        Command::Invoke
        | Command::Toggle
        | Command::Select
        | Command::Expand
        | Command::Collapse
        | Command::Focus => {
            let (x, y) = point()?;
            format!("pyautogui.click({x}, {y})")
        }
        Command::SetValue(text) => {
            if !typeable(text) {
                return Err(BackendError::Unsupported);
            }
            let (x, y) = point()?;
            format!(
                "pyautogui.click({x}, {y}); {SETTLE}; pyautogui.hotkey('ctrl', 'a'); pyautogui.press('backspace'); pyautogui.write({}, interval=0.01)",
                literal(text)
            )
        }
        Command::Key(chord) => hotkey(chord),
        Command::Scroll(direction) => {
            let (x, y) = point()?;
            match direction {
                Direction::Up => format!("pyautogui.scroll({SCROLL_CLICKS}, x={x}, y={y})"),
                Direction::Down => format!("pyautogui.scroll(-{SCROLL_CLICKS}, x={x}, y={y})"),
                Direction::Left => format!("pyautogui.hscroll(-{SCROLL_CLICKS}, x={x}, y={y})"),
                Direction::Right => format!("pyautogui.hscroll({SCROLL_CLICKS}, x={x}, y={y})"),
            }
        }
        Command::ScrollIntoView | Command::Navigate(_) | Command::Tool { .. } => {
            return Err(BackendError::Unsupported);
        }
    };
    Ok(format!("{code}; {SETTLE}"))
}
