use std::collections::HashSet;

use compuse_contracts::text::ordinal_ignore_case_key;
use compuse_requests::limits::{MAX_SOURCE_COUNT, MIN_SOURCE_COUNT};
use compuse_requests::{
    ApplicationSurfaceError, ApplicationSurfaceTarget, DropFilesRequest, DropFilesRequestError,
    FilesystemContainerTarget, PhysicalFileSource, SourceItem, TargetSelector, TransferEffect,
};

use crate::timestamp::{instant_from_proto, instant_to_proto, parse_correlation_id};
use crate::v1::{self, source_item::Identity, target_selector::Selector};
use crate::{ProtocolError, ProtocolErrorCode};

pub fn drop_files_request_to_proto(request: &DropFilesRequest) -> v1::DropFilesRequest {
    v1::DropFilesRequest {
        correlation_id: request.correlation_id().to_string(),
        sources: request.sources().iter().map(source_to_proto).collect(),
        effect: effect_to_proto(request.effect()) as i32,
        target: Some(target_to_proto(request.target())),
        deadline: request.deadline().map(instant_to_proto),
    }
}

pub fn drop_files_request_from_proto(
    message: &v1::DropFilesRequest,
) -> Result<DropFilesRequest, ProtocolError> {
    let correlation_id = parse_correlation_id(&message.correlation_id)?;
    let effect = effect_from_proto(message.effect)?;
    let deadline = message
        .deadline
        .as_ref()
        .map(|deadline| {
            instant_from_proto(deadline).ok_or_else(|| {
                ProtocolError::new(
                    ProtocolErrorCode::InvalidDeadline,
                    "deadline",
                    "The request deadline is missing or not exactly representable.",
                )
            })
        })
        .transpose()?;
    let target = target_from_proto(message.target.as_ref())?;
    if !(MIN_SOURCE_COUNT..=MAX_SOURCE_COUNT).contains(&message.sources.len()) {
        return Err(source_count_error());
    }
    let mut seen = HashSet::with_capacity(message.sources.len());
    let mut sources = Vec::with_capacity(message.sources.len());
    for (index, item) in message.sources.iter().enumerate() {
        let source = source_from_proto(item, index)?;
        if !seen.insert(ordinal_ignore_case_key(source.identity_path())) {
            return Err(duplicate_source_error(index));
        }
        sources.push(source);
    }
    DropFilesRequest::new(correlation_id, sources, effect, target, deadline).map_err(|error| {
        match error {
            DropFilesRequestError::SourceCount => source_count_error(),
            DropFilesRequestError::DuplicateSource { index } => duplicate_source_error(index),
        }
    })
}

fn source_count_error() -> ProtocolError {
    ProtocolError::new(
        ProtocolErrorCode::InvalidSource,
        "sources",
        "A drop_files request requires 1 to 1024 source items.",
    )
}

fn duplicate_source_error(index: usize) -> ProtocolError {
    ProtocolError::new(
        ProtocolErrorCode::InvalidSource,
        format!("sources[{index}].physical_file.absolute_path"),
        "Source items must not contain duplicate physical-file paths.",
    )
}

fn effect_to_proto(effect: TransferEffect) -> v1::TransferEffect {
    match effect {
        TransferEffect::Copy => v1::TransferEffect::Copy,
        TransferEffect::Move => v1::TransferEffect::Move,
    }
}

fn effect_from_proto(value: i32) -> Result<TransferEffect, ProtocolError> {
    match v1::TransferEffect::try_from(value) {
        Ok(v1::TransferEffect::Copy) => Ok(TransferEffect::Copy),
        Ok(v1::TransferEffect::Move) => Ok(TransferEffect::Move),
        Ok(v1::TransferEffect::Unspecified) | Err(_) => Err(ProtocolError::new(
            ProtocolErrorCode::UnsupportedTransferEffect,
            "effect",
            "The transfer effect is not a supported semantic value.",
        )),
    }
}

fn source_to_proto(source: &SourceItem) -> v1::SourceItem {
    match source {
        SourceItem::PhysicalFile(file) => v1::SourceItem {
            identity: Some(Identity::PhysicalFile(v1::PhysicalFileSource {
                absolute_path: file.absolute_path().to_owned(),
            })),
        },
    }
}

fn source_from_proto(item: &v1::SourceItem, index: usize) -> Result<SourceItem, ProtocolError> {
    let Some(Identity::PhysicalFile(file)) = &item.identity else {
        return Err(ProtocolError::new(
            ProtocolErrorCode::InvalidSource,
            format!("sources[{index}].identity"),
            "The source identity is not a supported semantic value.",
        ));
    };
    PhysicalFileSource::new(&file.absolute_path)
        .map(SourceItem::PhysicalFile)
        .map_err(|_| {
            ProtocolError::new(
                ProtocolErrorCode::InvalidSource,
                format!("sources[{index}].physical_file.absolute_path"),
                "The source path is not a valid absolute Windows path.",
            )
        })
}

fn target_to_proto(target: &TargetSelector) -> v1::TargetSelector {
    let selector = match target {
        TargetSelector::FilesystemContainer(container) => {
            Selector::FilesystemContainer(v1::FilesystemContainerTarget {
                absolute_path: container.absolute_path().to_owned(),
            })
        }
        TargetSelector::ApplicationSurface(surface) => {
            Selector::ApplicationSurface(v1::ApplicationSurfaceTarget {
                process_image_name: surface.process_image_name().to_owned(),
                window_class: surface.window_class().map(str::to_owned),
                window_title: surface.window_title().map(str::to_owned),
                hwnd_hint: surface.hwnd_hint(),
                process_id_hint: surface.process_id_hint(),
            })
        }
    };
    v1::TargetSelector {
        selector: Some(selector),
    }
}

fn target_from_proto(target: Option<&v1::TargetSelector>) -> Result<TargetSelector, ProtocolError> {
    match target.and_then(|target| target.selector.as_ref()) {
        Some(Selector::FilesystemContainer(container)) => {
            FilesystemContainerTarget::new(&container.absolute_path)
                .map(TargetSelector::FilesystemContainer)
                .map_err(|_| {
                    ProtocolError::new(
                        ProtocolErrorCode::InvalidTarget,
                        "target.filesystem_container.absolute_path",
                        "The filesystem container path is not a valid absolute Windows path.",
                    )
                })
        }
        Some(Selector::ApplicationSurface(surface)) => ApplicationSurfaceTarget::new(
            surface.process_image_name.as_str(),
            surface.window_class.clone(),
            surface.window_title.clone(),
            surface.hwnd_hint,
            surface.process_id_hint,
        )
        .map(TargetSelector::ApplicationSurface)
        .map_err(application_surface_error),
        None => Err(ProtocolError::new(
            ProtocolErrorCode::InvalidTarget,
            "target",
            "A drop_files request requires exactly one target selector.",
        )),
    }
}

fn application_surface_error(error: ApplicationSurfaceError) -> ProtocolError {
    let (field, message) = match error {
        ApplicationSurfaceError::InvalidProcessImageName => (
            "process_image_name",
            "The process image name is not a valid file name.",
        ),
        ApplicationSurfaceError::ZeroHwndHint => (
            "hwnd_hint",
            "A window handle hint cannot be zero when provided.",
        ),
        ApplicationSurfaceError::ZeroProcessIdHint => (
            "process_id_hint",
            "A process id hint cannot be zero when provided.",
        ),
        ApplicationSurfaceError::InvalidWindowClass => (
            "window_class",
            "The window class is not a valid contract value.",
        ),
        ApplicationSurfaceError::InvalidWindowTitle => (
            "window_title",
            "The window title is not a valid contract value.",
        ),
    };
    ProtocolError::new(
        ProtocolErrorCode::InvalidTarget,
        format!("target.application_surface.{field}"),
        message,
    )
}
