use std::io::{self, Write};
use std::process::{Command, Stdio};

pub const DEFAULT_SERVICE: &str = "compuse";

pub fn is_available() -> bool {
    let secret_tool = Command::new("secret-tool")
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if !secret_tool {
        return false;
    }
    Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.freedesktop.secrets",
            "--object-path",
            "/org/freedesktop/secrets",
            "--method",
            "org.freedesktop.DBus.Peer.Ping",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

pub fn store_secret(service: &str, account: &str, secret: &str) -> io::Result<()> {
    if service.trim().is_empty() || account.trim().is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "service and account must be non-empty",
        ));
    }
    let label = format!("Compuse ({account})");
    let mut child = Command::new("secret-tool")
        .args([
            "store", "--label", &label, "service", service, "account", account,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(secret.as_bytes())?;
    }
    let output = child.wait_with_output()?;
    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(io::Error::other(format!(
            "secret-tool store failed: {}",
            stderr.trim()
        )))
    }
}

pub fn lookup_secret(service: &str, account: &str) -> io::Result<Option<String>> {
    if service.trim().is_empty() || account.trim().is_empty() {
        return Ok(None);
    }
    let output = Command::new("secret-tool")
        .args(["lookup", "service", service, "account", account])
        .stdin(Stdio::null())
        .output()?;
    if !output.status.success() {
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if text.is_empty() {
        Ok(None)
    } else {
        Ok(Some(text))
    }
}

pub fn delete_secret(service: &str, account: &str) -> io::Result<()> {
    if service.trim().is_empty() || account.trim().is_empty() {
        return Ok(());
    }
    let output = Command::new("secret-tool")
        .args(["clear", "service", service, "account", account])
        .stdin(Stdio::null())
        .output()?;
    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(io::Error::other(format!(
            "secret-tool clear failed: {}",
            stderr.trim()
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_empty_service_or_account() {
        assert!(store_secret("", "FIREWORKS_API_KEY", "secret").is_err());
        assert!(store_secret(DEFAULT_SERVICE, " ", "secret").is_err());
        assert_eq!(lookup_secret("", "FIREWORKS_API_KEY").unwrap(), None);
    }
}
