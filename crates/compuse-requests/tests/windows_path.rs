use compuse_requests::limits::{MAX_COMPONENT_LENGTH, MAX_PATH_LENGTH};
use compuse_requests::{
    FilesystemContainerTarget, InvalidWindowsPath, PhysicalFileSource, normalize_absolute,
};

fn normalized(path: &str) -> String {
    let source = PhysicalFileSource::new(path).unwrap();
    let container = FilesystemContainerTarget::new(path).unwrap();
    assert_eq!(source.absolute_path(), container.absolute_path());
    source.absolute_path().to_owned()
}

#[test]
fn drive_absolute_paths_are_normalized_lexically() {
    let cases = [
        (r"C:\src\a.txt", r"C:\src\a.txt"),
        ("C:/src/a.txt", r"C:\src\a.txt"),
        (r"C:\foo\..\bar", r"C:\bar"),
        (r"C:\foo\.\bar", r"C:\foo\bar"),
        (r"C:\foo\", r"C:\foo"),
        (r"C:\", r"C:\"),
        (r"C:\foo\bar\..\..", r"C:\"),
        (r"d:\Temp\file.txt", r"d:\Temp\file.txt"),
        (r"C:\文档\file.txt", r"C:\文档\file.txt"),
    ];
    for (input, expected) in cases {
        assert_eq!(normalized(input), expected, "{input:?}");
    }
}

#[test]
fn unc_paths_are_normalized() {
    let cases = [
        (r"\\server\share", r"\\server\share"),
        (r"\\server\share\", r"\\server\share"),
        ("//server/share/dir", r"\\server\share\dir"),
        (r"\\server\share\foo\..\bar", r"\\server\share\bar"),
    ];
    for (input, expected) in cases {
        assert_eq!(normalized(input), expected, "{input:?}");
    }
}

#[test]
fn relative_device_and_malformed_paths_are_rejected() {
    let too_long = "a".repeat(MAX_PATH_LENGTH + 1);
    let long_component = format!(r"C:\{}", "a".repeat(MAX_COMPONENT_LENGTH + 1));
    let rejected = [
        r"src\a.txt",
        r"\src\a.txt",
        r"C:src\a.txt",
        "C:",
        r"\\?\C:\src\a.txt",
        r"\\.\C:\src\a.txt",
        r"\??\C:\src\a.txt",
        r"\\server",
        r"\\server\",
        r"\\\server\share",
        "",
        r" C:\src\a.txt",
        "C:\\src\\a.txt ",
        "C:\\src\\a.txt\t",
        "C:\\foo\0bar",
        r"C:\foo*",
        r"C:\foo?",
        r"C:\foo:stream",
        "C:\\foo\"bar",
        r"C:\..",
        r"C:\foo\\bar",
        r"C:\foo ",
        r"C:\foo.",
        r"C:\CON",
        r"C:\con.txt",
        r"C:\PRN\file.txt",
        r"\\server\share\..",
        too_long.as_str(),
        long_component.as_str(),
    ];
    for path in rejected {
        assert_eq!(
            PhysicalFileSource::new(path),
            Err(InvalidWindowsPath),
            "{path:?}"
        );
        assert_eq!(
            FilesystemContainerTarget::new(path),
            Err(InvalidWindowsPath),
            "{path:?}"
        );
    }
}

#[test]
fn long_but_legal_paths_are_accepted() {
    let path = format!(r"C:\{}\{}.txt", "a".repeat(240), "b".repeat(240));
    assert_eq!(normalize_absolute(&path).unwrap(), path);
}

#[test]
fn component_length_counts_utf16_code_units() {
    let at_limit = format!(r"C:\{}", "😀".repeat(127));
    assert!(normalize_absolute(&at_limit).is_ok());
    let over_limit = format!(r"C:\{}", "😀".repeat(128));
    assert_eq!(normalize_absolute(&over_limit), Err(InvalidWindowsPath));
}
