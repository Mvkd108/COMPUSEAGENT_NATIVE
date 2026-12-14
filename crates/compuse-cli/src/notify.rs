use std::process::{Command, Stdio};

pub fn send_notification(title: &str, body: &str) -> Result<(), String> {
    let safe_title = sanitize(title, 80);
    let safe_body = sanitize(body, 240);
    send_platform(&safe_title, &safe_body)
}

fn sanitize(text: &str, limit: usize) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(limit)
        .collect()
}

#[cfg(windows)]
fn send_platform(title: &str, body: &str) -> Result<(), String> {
    const SCRIPT: &str = "$ErrorActionPreference = 'Stop'; \
        [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null; \
        [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] | Out-Null; \
        $t = [System.Security.SecurityElement]::Escape($env:COMPUSE_NOTIFY_TITLE); \
        $b = [System.Security.SecurityElement]::Escape($env:COMPUSE_NOTIFY_BODY); \
        $xml = New-Object Windows.Data.Xml.Dom.XmlDocument; \
        $xml.LoadXml(\"<toast><visual><binding template='ToastText02'><text id='1'>$t</text><text id='2'>$b</text></binding></visual></toast>\"); \
        $toast = [Windows.UI.Notifications.ToastNotification]::new($xml); \
        [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('Compuse').Show($toast)";

    let status = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .env("COMPUSE_NOTIFY_TITLE", title)
        .env("COMPUSE_NOTIFY_BODY", body)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|error| format!("toast notification failed: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("toast notification exited with {status}"))
    }
}

#[cfg(target_os = "macos")]
fn send_platform(title: &str, body: &str) -> Result<(), String> {
    let status = Command::new("osascript")
        .args([
            "-e",
            "on run argv\ndisplay notification (item 2 of argv) with title (item 1 of argv)\nend run",
            "--",
            title,
            body,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|error| format!("osascript notification failed: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("osascript notification exited with {status}"))
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn send_platform(title: &str, body: &str) -> Result<(), String> {
    let status = Command::new("notify-send")
        .args(["--", title, body])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|error| format!("notify-send failed: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("notify-send exited with {status}"))
    }
}
