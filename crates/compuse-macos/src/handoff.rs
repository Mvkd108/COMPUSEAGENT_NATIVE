use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSAlert, NSAlertSecondButtonReturn, NSAlertThirdButtonReturn, NSApplication,
    NSApplicationActivationPolicy,
};
use objc2_foundation::NSString;

fn run_dialog(
    mtm: MainThreadMarker,
    title: &str,
    detail: &str,
    buttons: &[&str],
) -> objc2_app_kit::NSModalResponse {
    let dialog = NSAlert::new(mtm);
    dialog.setMessageText(&NSString::from_str(title));
    dialog.setInformativeText(&NSString::from_str(detail));
    for title in buttons {
        let _ = dialog.addButtonWithTitle(&NSString::from_str(title));
    }
    dialog.runModal()
}

pub fn execute_login_handoff(application: &str, action: &str) -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let app = NSApplication::sharedApplication(mtm);
    let previous = app.activationPolicy();
    if !app.setActivationPolicy(NSApplicationActivationPolicy::Accessory) {
        return false;
    }
    app.activate();
    let choice = run_dialog(
        mtm,
        "Compuse — Login Required",
        &format!(
            "Compuse paused for sign-in to {application}. It will not read or enter your credentials."
        ),
        &[
            "Cancel Task",
            "Sign In Yourself",
            "Use Your Password Manager",
        ],
    );
    let instructions = if choice == NSAlertSecondButtonReturn {
        Some("Switch to the app and sign in yourself.")
    } else if choice == NSAlertThirdButtonReturn {
        Some("Switch to the app and use your password manager yourself.")
    } else {
        None
    };
    let resume = instructions.is_some_and(|instruction| {
        run_dialog(
            mtm,
            "Compuse — Waiting for Sign-In",
            &format!("{instruction} Return here when ready. Continue approves the pending {action} action in {application}."),
            &["Cancel Task", "Continue"],
        ) == NSAlertSecondButtonReturn
    });
    let _ = app.setActivationPolicy(previous);
    resume
}
