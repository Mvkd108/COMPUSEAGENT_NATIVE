use std::fmt;

use compuse_contracts::text::{is_control, is_valid_text};

use crate::limits::MAX_WINDOW_TEXT_LENGTH;
use crate::windows_path::{InvalidWindowsPath, normalize_absolute, validate_file_name};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FilesystemContainerTarget {
    absolute_path: String,
}

impl FilesystemContainerTarget {
    pub fn new(path: &str) -> Result<Self, InvalidWindowsPath> {
        Ok(Self {
            absolute_path: normalize_absolute(path)?,
        })
    }

    pub fn absolute_path(&self) -> &str {
        &self.absolute_path
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ApplicationSurfaceTarget {
    process_image_name: String,
    window_class: Option<String>,
    window_title: Option<String>,
    hwnd_hint: Option<u64>,
    process_id_hint: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApplicationSurfaceError {
    InvalidProcessImageName,
    ZeroHwndHint,
    ZeroProcessIdHint,
    InvalidWindowClass,
    InvalidWindowTitle,
}

impl ApplicationSurfaceTarget {
    pub fn new(
        process_image_name: impl Into<String>,
        window_class: Option<String>,
        window_title: Option<String>,
        hwnd_hint: Option<u64>,
        process_id_hint: Option<u32>,
    ) -> Result<Self, ApplicationSurfaceError> {
        let process_image_name = process_image_name.into();
        validate_file_name(&process_image_name)
            .map_err(|_| ApplicationSurfaceError::InvalidProcessImageName)?;
        if hwnd_hint == Some(0) {
            return Err(ApplicationSurfaceError::ZeroHwndHint);
        }
        if process_id_hint == Some(0) {
            return Err(ApplicationSurfaceError::ZeroProcessIdHint);
        }
        if !is_valid_optional_window_text(window_class.as_deref()) {
            return Err(ApplicationSurfaceError::InvalidWindowClass);
        }
        if !is_valid_optional_window_text(window_title.as_deref()) {
            return Err(ApplicationSurfaceError::InvalidWindowTitle);
        }
        Ok(Self {
            process_image_name,
            window_class,
            window_title,
            hwnd_hint,
            process_id_hint,
        })
    }

    pub fn process_image_name(&self) -> &str {
        &self.process_image_name
    }

    pub fn window_class(&self) -> Option<&str> {
        self.window_class.as_deref()
    }

    pub fn window_title(&self) -> Option<&str> {
        self.window_title.as_deref()
    }

    pub fn hwnd_hint(&self) -> Option<u64> {
        self.hwnd_hint
    }

    pub fn process_id_hint(&self) -> Option<u32> {
        self.process_id_hint
    }
}

fn is_valid_optional_window_text(value: Option<&str>) -> bool {
    value.is_none_or(|text| {
        is_valid_text(text, MAX_WINDOW_TEXT_LENGTH) && !text.chars().any(is_control)
    })
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TargetSelector {
    FilesystemContainer(FilesystemContainerTarget),
    ApplicationSurface(ApplicationSurfaceTarget),
}

impl fmt::Display for ApplicationSurfaceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::InvalidProcessImageName => "the process image name is not a valid file name",
            Self::ZeroHwndHint => "a window handle hint cannot be zero when provided",
            Self::ZeroProcessIdHint => "a process id hint cannot be zero when provided",
            Self::InvalidWindowClass => {
                "a window class must be 1 to 1024 UTF-16 code units, not whitespace-only, and free of control characters"
            }
            Self::InvalidWindowTitle => {
                "a window title must be 1 to 1024 UTF-16 code units, not whitespace-only, and free of control characters"
            }
        })
    }
}

impl std::error::Error for ApplicationSurfaceError {}
