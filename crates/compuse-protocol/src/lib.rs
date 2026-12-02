mod drop_files;
mod error;
mod operation_result;
mod timestamp;

pub use drop_files::{drop_files_request_from_proto, drop_files_request_to_proto};
pub use error::{ProtocolError, ProtocolErrorCode};
pub use operation_result::{operation_result_from_proto, operation_result_to_proto};

#[allow(clippy::all)]
pub mod v1 {
    include!(concat!(env!("OUT_DIR"), "/compuse.v1.rs"));
}
