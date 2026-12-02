use std::error::Error;
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn Error>> {
    let proto_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../proto");
    let schemas = [
        proto_root.join("compuse/v1/operation_result.proto"),
        proto_root.join("compuse/v1/drop_files.proto"),
    ];
    for schema in &schemas {
        println!("cargo:rerun-if-changed={}", schema.display());
    }
    let mut config = prost_build::Config::new();
    config.protoc_executable(protoc_bin_vendored::protoc_bin_path()?);
    config.compile_protos(
        &schemas,
        &[proto_root, protoc_bin_vendored::include_path()?],
    )?;
    Ok(())
}
