#![cfg(windows)]

use compuse_agent::Backend;
use compuse_windows::{WindowTarget, WindowsBackend};

#[test]
#[ignore = "needs an interactive desktop with a foreground window"]
fn foreground_window_snapshot_has_elements_with_unique_handles() {
    let target = WindowTarget::foreground().expect("a foreground window");
    let mut backend = WindowsBackend::attach(target).expect("attach");
    let snapshot = backend.snapshot().expect("snapshot");
    assert!(!snapshot.elements.is_empty());
    assert!(!snapshot.application.is_empty());
    let mut handles: Vec<_> = snapshot
        .elements
        .iter()
        .map(|element| element.handle.clone())
        .collect();
    let count = handles.len();
    handles.sort_by(|left, right| left.as_bytes().cmp(right.as_bytes()));
    handles.dedup();
    assert_eq!(handles.len(), count);
}
