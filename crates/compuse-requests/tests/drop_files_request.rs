use compuse_contracts::{CorrelationId, UtcInstant};
use compuse_requests::limits::MAX_SOURCE_COUNT;
use compuse_requests::{
    ApplicationSurfaceError, ApplicationSurfaceTarget, DropFilesRequest, DropFilesRequestError,
    FilesystemContainerTarget, InvalidFileName, PhysicalFileSource, SourceItem, TargetSelector,
    TransferEffect, validate_file_name,
};

fn id() -> CorrelationId {
    CorrelationId::parse("abcdef01-2345-6789-abcd-ef0123456789").unwrap()
}

fn file(path: &str) -> SourceItem {
    SourceItem::PhysicalFile(PhysicalFileSource::new(path).unwrap())
}

fn container(path: &str) -> TargetSelector {
    TargetSelector::FilesystemContainer(FilesystemContainerTarget::new(path).unwrap())
}

fn surface(
    name: &str,
    class: Option<&str>,
    title: Option<&str>,
    hwnd: Option<u64>,
    pid: Option<u32>,
) -> Result<ApplicationSurfaceTarget, ApplicationSurfaceError> {
    ApplicationSurfaceTarget::new(
        name,
        class.map(str::to_owned),
        title.map(str::to_owned),
        hwnd,
        pid,
    )
}

#[test]
fn copy_to_container_preserves_order_and_omits_deadline() {
    let request = DropFilesRequest::new(
        id(),
        vec![file(r"C:\src\a.txt"), file(r"C:\src\b.txt")],
        TransferEffect::Copy,
        container(r"C:\dst"),
        None,
    )
    .unwrap();
    assert_eq!(request.correlation_id(), id());
    assert_eq!(request.effect(), TransferEffect::Copy);
    let paths: Vec<_> = request
        .sources()
        .iter()
        .map(SourceItem::identity_path)
        .collect();
    assert_eq!(paths, [r"C:\src\a.txt", r"C:\src\b.txt"]);
    assert_eq!(request.target(), &container(r"C:\dst"));
    assert_eq!(request.deadline(), None);
}

#[test]
fn move_to_application_surface_preserves_hints_and_deadline() {
    let target = surface(
        "WINWORD.EXE",
        Some("OpusApp"),
        Some("Document1 - Word"),
        Some(0x1234),
        Some(4321),
    )
    .unwrap();
    let deadline = UtcInstant::from_unix(1_767_225_600, 0).unwrap();
    let request = DropFilesRequest::new(
        id(),
        vec![file(r"C:\src\memo.docx")],
        TransferEffect::Move,
        TargetSelector::ApplicationSurface(target),
        Some(deadline),
    )
    .unwrap();
    let TargetSelector::ApplicationSurface(surface) = request.target() else {
        panic!("expected an application surface");
    };
    assert_eq!(surface.process_image_name(), "WINWORD.EXE");
    assert_eq!(surface.window_class(), Some("OpusApp"));
    assert_eq!(surface.window_title(), Some("Document1 - Word"));
    assert_eq!(surface.hwnd_hint(), Some(0x1234));
    assert_eq!(surface.process_id_hint(), Some(4321));
    assert_eq!(request.effect(), TransferEffect::Move);
    assert_eq!(request.deadline(), Some(deadline));
}

#[test]
fn duplicate_sources_are_rejected_case_insensitively() {
    let result = DropFilesRequest::new(
        id(),
        vec![file(r"C:\src\a.txt"), file(r"C:\SRC\A.TXT")],
        TransferEffect::Copy,
        container(r"C:\dst"),
        None,
    );
    assert_eq!(
        result,
        Err(DropFilesRequestError::DuplicateSource { index: 1 })
    );
}

#[test]
fn non_ascii_case_folding_matches_ordinal_ignore_case() {
    let distinct = DropFilesRequest::new(
        id(),
        vec![file(r"C:\straße.txt"), file(r"C:\STRASSE.txt")],
        TransferEffect::Copy,
        container(r"C:\dst"),
        None,
    );
    assert!(distinct.is_ok());
    let same = DropFilesRequest::new(
        id(),
        vec![file(r"C:\éclair.txt"), file(r"C:\ÉCLAIR.TXT")],
        TransferEffect::Copy,
        container(r"C:\dst"),
        None,
    );
    assert_eq!(
        same,
        Err(DropFilesRequestError::DuplicateSource { index: 1 })
    );
}

#[test]
fn source_count_must_be_between_one_and_the_maximum() {
    let empty = DropFilesRequest::new(
        id(),
        vec![],
        TransferEffect::Copy,
        container(r"C:\dst"),
        None,
    );
    assert_eq!(empty, Err(DropFilesRequestError::SourceCount));
    let sources = |count: usize| {
        (0..count)
            .map(|index| file(&format!(r"C:\src\f{index}.txt")))
            .collect()
    };
    let maximum = DropFilesRequest::new(
        id(),
        sources(MAX_SOURCE_COUNT),
        TransferEffect::Copy,
        container(r"C:\dst"),
        None,
    );
    assert_eq!(maximum.unwrap().sources().len(), MAX_SOURCE_COUNT);
    let too_many = DropFilesRequest::new(
        id(),
        sources(MAX_SOURCE_COUNT + 1),
        TransferEffect::Copy,
        container(r"C:\dst"),
        None,
    );
    assert_eq!(too_many, Err(DropFilesRequestError::SourceCount));
}

#[test]
fn application_surface_rejects_invalid_names_and_hints() {
    let cases = [
        (
            surface("", None, None, None, None),
            ApplicationSurfaceError::InvalidProcessImageName,
        ),
        (
            surface(r"C:\Windows\notepad.exe", None, None, None, None),
            ApplicationSurfaceError::InvalidProcessImageName,
        ),
        (
            surface("notepad/exe", None, None, None, None),
            ApplicationSurfaceError::InvalidProcessImageName,
        ),
        (
            surface("CON.exe", None, None, None, None),
            ApplicationSurfaceError::InvalidProcessImageName,
        ),
        (
            surface("notepad.exe", Some("   "), None, None, None),
            ApplicationSurfaceError::InvalidWindowClass,
        ),
        (
            surface("notepad.exe", Some("bad\u{7}"), None, None, None),
            ApplicationSurfaceError::InvalidWindowClass,
        ),
        (
            surface("notepad.exe", None, Some(""), None, None),
            ApplicationSurfaceError::InvalidWindowTitle,
        ),
        (
            surface("notepad.exe", None, None, Some(0), None),
            ApplicationSurfaceError::ZeroHwndHint,
        ),
        (
            surface("notepad.exe", None, None, None, Some(0)),
            ApplicationSurfaceError::ZeroProcessIdHint,
        ),
    ];
    for (result, expected) in cases {
        assert_eq!(result, Err(expected));
    }
}

#[test]
fn file_names_follow_windows_rules() {
    for name in ["notepad.exe", "a", "WINWORD.EXE", "文档.exe"] {
        assert_eq!(validate_file_name(name), Ok(()), "{name:?}");
    }
    for name in [
        ".", "..", " a", "a ", "a.", "nul", "Aux.txt", "a<b", "a|b", "a\u{1}",
    ] {
        assert_eq!(validate_file_name(name), Err(InvalidFileName), "{name:?}");
    }
}
