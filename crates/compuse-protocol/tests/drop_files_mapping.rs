use compuse_contracts::{CorrelationId, UtcInstant};
use compuse_protocol::v1::{self, source_item::Identity, target_selector::Selector};
use compuse_protocol::{
    ProtocolErrorCode, drop_files_request_from_proto, drop_files_request_to_proto,
};
use compuse_requests::{
    ApplicationSurfaceTarget, DropFilesRequest, FilesystemContainerTarget, PhysicalFileSource,
    SourceItem, TargetSelector, TransferEffect,
};

const CORRELATION: &str = "abcdef01-2345-6789-abcd-ef0123456789";

fn source(path: &str) -> v1::SourceItem {
    v1::SourceItem {
        identity: Some(Identity::PhysicalFile(v1::PhysicalFileSource {
            absolute_path: path.to_owned(),
        })),
    }
}

fn container(path: &str) -> Option<v1::TargetSelector> {
    Some(v1::TargetSelector {
        selector: Some(Selector::FilesystemContainer(
            v1::FilesystemContainerTarget {
                absolute_path: path.to_owned(),
            },
        )),
    })
}

fn surface(target: v1::ApplicationSurfaceTarget) -> Option<v1::TargetSelector> {
    Some(v1::TargetSelector {
        selector: Some(Selector::ApplicationSurface(target)),
    })
}

fn notepad() -> v1::ApplicationSurfaceTarget {
    v1::ApplicationSurfaceTarget {
        process_image_name: "notepad.exe".to_owned(),
        ..Default::default()
    }
}

fn copy_request() -> v1::DropFilesRequest {
    v1::DropFilesRequest {
        correlation_id: CORRELATION.to_owned(),
        sources: vec![source(r"C:\src\a.txt")],
        effect: v1::TransferEffect::Copy as i32,
        target: container(r"C:\dst"),
        deadline: None,
    }
}

fn assert_rejected(message: &v1::DropFilesRequest, code: ProtocolErrorCode, field_path: &str) {
    let error = drop_files_request_from_proto(message).unwrap_err();
    assert_eq!(
        (error.code(), error.field_path()),
        (code, field_path),
        "{message:?}"
    );
}

fn round_trip(request: &DropFilesRequest) -> DropFilesRequest {
    drop_files_request_from_proto(&drop_files_request_to_proto(request)).unwrap()
}

#[test]
fn copy_to_container_round_trips() {
    let request = drop_files_request_from_proto(&copy_request()).unwrap();
    assert_eq!(round_trip(&request), request);
    assert_eq!(request.effect(), TransferEffect::Copy);
}

#[test]
fn move_to_application_surface_round_trips_hints_and_deadline() {
    let request = DropFilesRequest::new(
        CorrelationId::parse(CORRELATION).unwrap(),
        vec![SourceItem::PhysicalFile(
            PhysicalFileSource::new(r"C:\src\memo.docx").unwrap(),
        )],
        TransferEffect::Move,
        TargetSelector::ApplicationSurface(
            ApplicationSurfaceTarget::new(
                "WINWORD.EXE",
                Some("OpusApp".to_owned()),
                Some("Document1 - Word".to_owned()),
                Some(0x0001_0002_0003),
                Some(4321),
            )
            .unwrap(),
        ),
        Some(UtcInstant::from_unix(1_767_225_600, 500_000_000).unwrap()),
    )
    .unwrap();
    let message = drop_files_request_to_proto(&request);
    assert_eq!(
        message.deadline,
        Some(prost_types::Timestamp {
            seconds: 1_767_225_600,
            nanos: 500_000_000
        })
    );
    assert_eq!(round_trip(&request), request);
}

#[test]
fn absent_optional_hints_stay_absent() {
    let request = drop_files_request_from_proto(&v1::DropFilesRequest {
        target: surface(notepad()),
        ..copy_request()
    })
    .unwrap();
    let Some(Selector::ApplicationSurface(target)) = drop_files_request_to_proto(&request)
        .target
        .unwrap()
        .selector
    else {
        panic!("expected an application surface");
    };
    assert_eq!(target, notepad());
}

#[test]
fn malformed_correlation_ids_are_rejected() {
    for value in [
        "ABCDEF01-2345-6789-ABCD-EF0123456789".to_owned(),
        format!(" {CORRELATION}"),
        String::new(),
        "not-a-guid".to_owned(),
    ] {
        let message = v1::DropFilesRequest {
            correlation_id: value,
            ..copy_request()
        };
        assert_rejected(
            &message,
            ProtocolErrorCode::InvalidCorrelationId,
            "correlation_id",
        );
    }
}

#[test]
fn unspecified_and_unknown_effects_are_rejected() {
    for effect in [v1::TransferEffect::Unspecified as i32, 99] {
        assert_rejected(
            &v1::DropFilesRequest {
                effect,
                ..copy_request()
            },
            ProtocolErrorCode::UnsupportedTransferEffect,
            "effect",
        );
    }
}

#[test]
fn invalid_sources_report_field_paths() {
    assert_rejected(
        &v1::DropFilesRequest {
            sources: vec![],
            ..copy_request()
        },
        ProtocolErrorCode::InvalidSource,
        "sources",
    );
    let too_many = (0..1025)
        .map(|index| source(&format!(r"C:\src\f{index}.txt")))
        .collect();
    assert_rejected(
        &v1::DropFilesRequest {
            sources: too_many,
            ..copy_request()
        },
        ProtocolErrorCode::InvalidSource,
        "sources",
    );
    assert_rejected(
        &v1::DropFilesRequest {
            sources: vec![v1::SourceItem { identity: None }],
            ..copy_request()
        },
        ProtocolErrorCode::InvalidSource,
        "sources[0].identity",
    );
    assert_rejected(
        &v1::DropFilesRequest {
            sources: vec![source(r"src\a.txt")],
            ..copy_request()
        },
        ProtocolErrorCode::InvalidSource,
        "sources[0].physical_file.absolute_path",
    );
    assert_rejected(
        &v1::DropFilesRequest {
            sources: vec![
                source(r"C:\src\a.txt"),
                source(r"C:\SRC\A.TXT"),
                source("relative"),
            ],
            ..copy_request()
        },
        ProtocolErrorCode::InvalidSource,
        "sources[1].physical_file.absolute_path",
    );
}

#[test]
fn invalid_targets_report_field_paths() {
    assert_rejected(
        &v1::DropFilesRequest {
            target: None,
            ..copy_request()
        },
        ProtocolErrorCode::InvalidTarget,
        "target",
    );
    assert_rejected(
        &v1::DropFilesRequest {
            target: Some(v1::TargetSelector { selector: None }),
            ..copy_request()
        },
        ProtocolErrorCode::InvalidTarget,
        "target",
    );
    assert_rejected(
        &v1::DropFilesRequest {
            target: container("relative"),
            ..copy_request()
        },
        ProtocolErrorCode::InvalidTarget,
        "target.filesystem_container.absolute_path",
    );
    let cases = [
        (
            v1::ApplicationSurfaceTarget {
                process_image_name: r"C:\notepad.exe".to_owned(),
                ..notepad()
            },
            "process_image_name",
        ),
        (
            v1::ApplicationSurfaceTarget {
                hwnd_hint: Some(0),
                ..notepad()
            },
            "hwnd_hint",
        ),
        (
            v1::ApplicationSurfaceTarget {
                process_id_hint: Some(0),
                ..notepad()
            },
            "process_id_hint",
        ),
        (
            v1::ApplicationSurfaceTarget {
                window_class: Some("  ".to_owned()),
                ..notepad()
            },
            "window_class",
        ),
        (
            v1::ApplicationSurfaceTarget {
                window_title: Some(String::new()),
                ..notepad()
            },
            "window_title",
        ),
    ];
    for (target, field) in cases {
        assert_rejected(
            &v1::DropFilesRequest {
                target: surface(target),
                ..copy_request()
            },
            ProtocolErrorCode::InvalidTarget,
            &format!("target.application_surface.{field}"),
        );
    }
}

#[test]
fn invalid_deadlines_are_rejected() {
    for (seconds, nanos) in [(0, 50), (0, -1), (253_402_300_800, 0)] {
        let message = v1::DropFilesRequest {
            deadline: Some(prost_types::Timestamp { seconds, nanos }),
            ..copy_request()
        };
        assert_rejected(&message, ProtocolErrorCode::InvalidDeadline, "deadline");
    }
}

#[test]
fn fields_are_validated_in_contract_order() {
    let everything_wrong = v1::DropFilesRequest {
        correlation_id: String::new(),
        sources: vec![],
        effect: 0,
        target: None,
        deadline: Some(prost_types::Timestamp {
            seconds: 0,
            nanos: 1,
        }),
    };
    assert_rejected(
        &everything_wrong,
        ProtocolErrorCode::InvalidCorrelationId,
        "correlation_id",
    );
    let message = v1::DropFilesRequest {
        correlation_id: CORRELATION.to_owned(),
        ..everything_wrong
    };
    assert_rejected(
        &message,
        ProtocolErrorCode::UnsupportedTransferEffect,
        "effect",
    );
    let message = v1::DropFilesRequest {
        effect: 1,
        ..message
    };
    assert_rejected(&message, ProtocolErrorCode::InvalidDeadline, "deadline");
    let message = v1::DropFilesRequest {
        deadline: None,
        ..message
    };
    assert_rejected(&message, ProtocolErrorCode::InvalidTarget, "target");
    let message = v1::DropFilesRequest {
        target: container(r"C:\dst"),
        ..message
    };
    assert_rejected(&message, ProtocolErrorCode::InvalidSource, "sources");
}

#[test]
fn forward_slash_source_paths_are_normalized() {
    let message = v1::DropFilesRequest {
        sources: vec![source("C:/src/a.txt")],
        ..copy_request()
    };
    let request = drop_files_request_from_proto(&message).unwrap();
    assert_eq!(request.sources()[0].identity_path(), r"C:\src\a.txt");
    assert_eq!(
        request.target(),
        &TargetSelector::FilesystemContainer(FilesystemContainerTarget::new(r"C:\dst").unwrap())
    );
}
