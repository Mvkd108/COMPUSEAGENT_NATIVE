use std::fmt;

use compuse_contracts::text::{is_control, utf16_len};

use crate::limits::{MAX_COMPONENT_LENGTH, MAX_PATH_LENGTH, MAX_PROCESS_IMAGE_NAME_LENGTH};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidWindowsPath;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidFileName;

const RESERVED_DEVICE_NAMES: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

const DEVICE_PREFIXES: [&str; 3] = [r"\\?\", r"\\.\", r"\??\"];

pub fn normalize_absolute(path: &str) -> Result<String, InvalidWindowsPath> {
    if !has_valid_length(path, MAX_PATH_LENGTH)
        || path.starts_with(char::is_whitespace)
        || path.ends_with(char::is_whitespace)
        || path.chars().any(is_control)
    {
        return Err(InvalidWindowsPath);
    }
    let normalized = path.replace('/', "\\");
    if DEVICE_PREFIXES
        .iter()
        .any(|prefix| normalized.starts_with(prefix))
    {
        return Err(InvalidWindowsPath);
    }
    let bytes = normalized.as_bytes();
    if bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\' {
        return normalize_drive_absolute(&normalized);
    }
    if normalized.starts_with(r"\\") && !normalized.starts_with(r"\\\") {
        return normalize_unc(&normalized);
    }
    Err(InvalidWindowsPath)
}

pub fn validate_file_name(name: &str) -> Result<(), InvalidFileName> {
    let valid = has_valid_length(name, MAX_PROCESS_IMAGE_NAME_LENGTH)
        && name != "."
        && name != ".."
        && !name.starts_with(char::is_whitespace)
        && !name.ends_with(char::is_whitespace)
        && !name.ends_with(['.', ' '])
        && !is_reserved_device_name(name)
        && !name
            .chars()
            .any(|character| is_control(character) || is_illegal_name_char(character));
    if valid { Ok(()) } else { Err(InvalidFileName) }
}

fn normalize_drive_absolute(path: &str) -> Result<String, InvalidWindowsPath> {
    let components = collapse(split_raw(&path[3..])?)?;
    let drive = &path[..1];
    finish(format!("{drive}:\\{}", components.join("\\")))
}

fn normalize_unc(path: &str) -> Result<String, InvalidWindowsPath> {
    let parts = split_raw(&path[2..])?;
    let [server, share, tail @ ..] = parts.as_slice() else {
        return Err(InvalidWindowsPath);
    };
    validate_component(server)?;
    validate_component(share)?;
    let tail = collapse(tail.to_vec())?;
    let mut result = format!(r"\\{server}\{share}");
    if !tail.is_empty() {
        result.push('\\');
        result.push_str(&tail.join("\\"));
    }
    finish(result)
}

fn split_raw(remainder: &str) -> Result<Vec<&str>, InvalidWindowsPath> {
    if remainder.is_empty() {
        return Ok(Vec::new());
    }
    let pieces: Vec<&str> = remainder.split('\\').collect();
    let last = pieces.len() - 1;
    let mut parts = Vec::with_capacity(pieces.len());
    for (index, piece) in pieces.into_iter().enumerate() {
        match (piece.is_empty(), index == last) {
            (true, true) => break,
            (true, false) => return Err(InvalidWindowsPath),
            (false, _) => parts.push(piece),
        }
    }
    Ok(parts)
}

fn collapse(parts: Vec<&str>) -> Result<Vec<&str>, InvalidWindowsPath> {
    let mut components = Vec::with_capacity(parts.len());
    for part in parts {
        match part {
            "." => {}
            ".." => {
                components.pop().ok_or(InvalidWindowsPath)?;
            }
            _ => {
                validate_component(part)?;
                components.push(part);
            }
        }
    }
    Ok(components)
}

fn validate_component(component: &str) -> Result<(), InvalidWindowsPath> {
    let valid = component != "."
        && component != ".."
        && has_valid_length(component, MAX_COMPONENT_LENGTH)
        && !component.ends_with(['.', ' '])
        && !component.starts_with(char::is_whitespace)
        && !is_reserved_device_name(component)
        && !component
            .chars()
            .any(|character| is_control(character) || is_illegal_name_char(character));
    if valid {
        Ok(())
    } else {
        Err(InvalidWindowsPath)
    }
}

fn finish(path: String) -> Result<String, InvalidWindowsPath> {
    if has_valid_length(&path, MAX_PATH_LENGTH) {
        Ok(path)
    } else {
        Err(InvalidWindowsPath)
    }
}

fn has_valid_length(value: &str, max_length: usize) -> bool {
    (1..=max_length).contains(&utf16_len(value))
}

fn is_reserved_device_name(component: &str) -> bool {
    let stem = component.split('.').next().unwrap_or(component);
    RESERVED_DEVICE_NAMES
        .iter()
        .any(|reserved| stem.eq_ignore_ascii_case(reserved))
}

fn is_illegal_name_char(character: char) -> bool {
    matches!(
        character,
        '<' | '>' | ':' | '"' | '|' | '?' | '*' | '\\' | '/'
    )
}

impl fmt::Display for InvalidWindowsPath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(
            "a Windows path must be absolute, lexically normalized, at most 32767 UTF-16 code units, and must not use device or relative prefixes",
        )
    }
}

impl std::error::Error for InvalidWindowsPath {}

impl fmt::Display for InvalidFileName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a process image name must be a file name of 1 to 255 UTF-16 code units without a directory")
    }
}

impl std::error::Error for InvalidFileName {}
