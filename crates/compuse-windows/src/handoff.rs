#![allow(unsafe_code)]

use std::time::Duration;

use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY,
    VK_CONTROL, VK_L, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    IDNO, IDYES, MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNOCANCEL,
    MessageBoxW,
};
use windows::core::PCWSTR;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginHandoffChoice {
    TriggerPasswordManager,
    UserManualSignIn,
    Cancel,
}

fn to_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn prompt_login_handoff(application: &str) -> LoginHandoffChoice {
    let title = to_wide(&format!("Compuse — Login Required ({application})"));
    let body = to_wide(&format!(
        "Compuse focused a password field in {application} and paused for your privacy.\n\n\
         • YES: Trigger your password manager autofill (Ctrl+Shift+L) and continue.\n\
         • NO: Sign in yourself, then click OK to let Compuse continue.\n\
         • CANCEL: Stop this task."
    ));
    let choice = unsafe {
        MessageBoxW(
            None,
            PCWSTR(body.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_YESNOCANCEL | MB_ICONINFORMATION | MB_TOPMOST | MB_SETFOREGROUND,
        )
    };
    if choice == IDYES {
        LoginHandoffChoice::TriggerPasswordManager
    } else if choice == IDNO {
        LoginHandoffChoice::UserManualSignIn
    } else {
        LoginHandoffChoice::Cancel
    }
}

pub fn wait_for_manual_sign_in(application: &str) {
    let title = to_wide(&format!("Compuse — Waiting for Sign-In ({application})"));
    let body = to_wide(&format!(
        "Finish signing in to {application}, then click OK to resume Compuse."
    ));
    unsafe {
        let _ = MessageBoxW(
            None,
            PCWSTR(body.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK | MB_ICONINFORMATION | MB_TOPMOST | MB_SETFOREGROUND,
        );
    }
}

pub fn trigger_password_manager_hotkey() {
    let make = |vk: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    Default::default()
                },
                ..Default::default()
            },
        },
    };
    let sequence = [
        make(VK_CONTROL, false),
        make(VK_SHIFT, false),
        make(VK_L, false),
        make(VK_L, true),
        make(VK_SHIFT, true),
        make(VK_CONTROL, true),
    ];
    unsafe {
        let _ = SendInput(&sequence, std::mem::size_of::<INPUT>() as i32);
    }
    std::thread::sleep(Duration::from_millis(900));
}

pub fn execute_login_handoff(application: &str) -> bool {
    match prompt_login_handoff(application) {
        LoginHandoffChoice::TriggerPasswordManager => {
            trigger_password_manager_hotkey();
            true
        }
        LoginHandoffChoice::UserManualSignIn => {
            wait_for_manual_sign_in(application);
            true
        }
        LoginHandoffChoice::Cancel => false,
    }
}
