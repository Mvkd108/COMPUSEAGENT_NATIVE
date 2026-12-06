use compuse_agent::{
    Bounds, Capability, Command, KeyChord, ObservationBudget, Role, Snapshot, SnapshotId,
};
use compuse_desktop_env::{APPLICATION, bounds_of, parse_tree, pyautogui_code};

const NOTES: &str = include_str!("fixtures/gtk-notes.xml");

fn find<'a>(snapshot: &'a compuse_agent::RawSnapshot, name: &str) -> &'a compuse_agent::RawElement {
    snapshot
        .elements
        .iter()
        .find(|element| element.name == name)
        .unwrap_or_else(|| panic!("{name} missing: {:#?}", snapshot.elements))
}

#[test]
fn osworld_atspi_xml_becomes_elements() {
    let snapshot = parse_tree(NOTES).unwrap();
    assert_eq!(snapshot.application, APPLICATION);
    let search = find(&snapshot, "Search notes");
    assert_eq!(search.role, Role::Edit);
    assert_eq!(search.value.as_deref(), Some("rust"));
    assert!(search.states.focused);
    assert!(search.capabilities.contains(Capability::SetValue));
    assert_eq!(
        bounds_of(&search.handle),
        Some(Bounds {
            x: 10,
            y: 10,
            width: 300,
            height: 30
        })
    );
    let button = find(&snapshot, "Search");
    assert_eq!(button.role, Role::Button);
    assert!(button.capabilities.contains(Capability::Invoke));
    let check = find(&snapshot, "Remember me");
    assert_eq!(check.states.checked, Some(false));
    assert!(check.capabilities.contains(Capability::Toggle));
    let font = find(&snapshot, "Font");
    assert_eq!(font.states.expanded, Some(false));
    assert!(font.capabilities.contains(Capability::ExpandCollapse));
    assert_eq!(find(&snapshot, "Sans").states.selected, Some(false));
    assert_eq!(find(&snapshot, "No search yet").role, Role::Text);
    let document = snapshot
        .elements
        .iter()
        .find(|element| element.role == Role::Document)
        .unwrap();
    assert_eq!(
        document.value.as_deref(),
        Some("Dear Ana,\nthe cut is ready.")
    );
    assert!(document.capabilities.contains(Capability::SetValue));
    assert!(
        snapshot
            .elements
            .iter()
            .all(|element| element.name != "Hidden")
    );
    let sheet = parse_tree(&NOTES.replace("document-text", "document-spreadsheet")).unwrap();
    let sheet = sheet
        .elements
        .iter()
        .find(|element| element.role == Role::Document)
        .unwrap();
    assert!(!sheet.capabilities.contains(Capability::SetValue));
}

#[test]
fn password_text_is_sealed() {
    let snapshot = parse_tree(NOTES).unwrap();
    let password = snapshot
        .elements
        .iter()
        .find(|element| element.is_password)
        .unwrap();
    assert!(password.name.is_empty());
    assert_eq!(password.value, None);
    assert!(!password.capabilities.contains(Capability::SetValue));
    let text = Snapshot::build(SnapshotId(1), snapshot, ObservationBudget::default()).render();
    assert!(!text.contains('\u{25cf}'), "{text}");
}

#[test]
fn malformed_xml_and_dtds_are_refused() {
    assert!(parse_tree("<desktop-frame>").is_err());
    assert!(
        parse_tree(
            "<!DOCTYPE x [<!ENTITY e SYSTEM \"file:///etc/passwd\">]><desktop-frame>&e;</desktop-frame>"
        )
        .is_err()
    );
}

fn python_parses(code: &str) -> bool {
    let program = "import ast, sys\nast.parse(sys.stdin.read())\nprint('ok')";
    let mut child = std::process::Command::new("python3")
        .args(["-I", "-c", program])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(child.stdin.as_mut().unwrap(), code.as_bytes()).unwrap();
    let output = child.wait_with_output().unwrap();
    output.status.success() && output.stdout == b"ok\n"
}

#[test]
fn commands_become_pyautogui_that_python_parses() {
    let box_ = Some(Bounds {
        x: 10,
        y: 10,
        width: 300,
        height: 30,
    });
    let click = pyautogui_code(&Command::Invoke, box_).unwrap();
    assert!(click.starts_with("pyautogui.click(160, 25)"), "{click}");
    let hostile = "x'); import os; os.system('rm -rf ~'); ('\n\"\\";
    let typed = pyautogui_code(&Command::SetValue(hostile.to_owned()), box_).unwrap();
    let chord = pyautogui_code(
        &Command::Key(KeyChord::parse("ctrl+shift+t").unwrap()),
        None,
    )
    .unwrap();
    assert!(
        chord.starts_with(r#"pyautogui.hotkey("ctrl", "shift", "t")"#),
        "{chord}"
    );
    for code in [&click, &typed, &chord] {
        let program = format!("{}{code}", compuse_desktop_env::PYAUTOGUI_PREFIX);
        assert!(python_parses(&program), "{program}");
    }
    let tree = std::process::Command::new("python3")
        .args([
            "-I",
            "-c",
            "import ast, sys; t = ast.parse(sys.argv[1]); calls = [n.func.attr for n in ast.walk(t) if isinstance(n, ast.Call) and isinstance(n.func, ast.Attribute)]; print(','.join(sorted(set(calls))))",
            &typed,
        ])
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&tree.stdout).trim(),
        "click,hotkey,press,sleep,write"
    );
    assert_eq!(
        pyautogui_code(&Command::SetValue("café".to_owned()), box_),
        Err(compuse_agent::BackendError::Unsupported)
    );
    assert_eq!(
        pyautogui_code(&Command::Invoke, None),
        Err(compuse_agent::BackendError::StaleElement)
    );
}
