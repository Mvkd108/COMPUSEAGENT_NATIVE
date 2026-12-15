#![cfg(windows)]

use compuse_windows::desktop::{find_window, list_windows};

#[test]
fn find_window_rejects_empty_query() {
    assert!(find_window("").is_none());
    assert!(find_window("   ").is_none());
}

#[test]
fn list_windows_returns_valid_entries_when_present() {
    let windows = list_windows();
    for win in &windows {
        assert_ne!(win.hwnd, 0);
        assert_ne!(win.process_id, 0);
        assert_ne!(win.process_id, std::process::id());
        assert!(!win.image_name.is_empty());
        assert!(!win.title.is_empty());
    }
}
