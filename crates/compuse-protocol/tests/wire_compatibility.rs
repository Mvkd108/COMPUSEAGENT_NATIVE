mod hex;

use compuse_contracts::{CorrelationId, OperationOutcome, OperationResult};
use compuse_protocol::v1;
use compuse_protocol::{
    drop_files_request_from_proto, drop_files_request_to_proto, operation_result_from_proto,
    operation_result_to_proto,
};
use compuse_requests::{
    DropFilesRequest, FilesystemContainerTarget, PhysicalFileSource, SourceItem, TargetSelector,
    TransferEffect,
};
use prost::Message;

const CORRELATION: &str = "abcdef01-2345-6789-abcd-ef0123456789";
const RESULT_HEX: &str =
    "0a2461626364656630312d323334352d363738392d616263642d6566303132333435363738391004";
const DROP_FILES_HEX: &str = "0a2461626364656630312d323334352d363738392d616263642d65663031323334353637383912100a0e0a0c433a5c7372635c612e7478741801220a0a080a06433a5c647374";
const UNKNOWN_VARINT_FIELD_HEX: &str = "980601";

fn canonical_drop_files() -> DropFilesRequest {
    DropFilesRequest::new(
        CorrelationId::parse(CORRELATION).unwrap(),
        vec![SourceItem::PhysicalFile(
            PhysicalFileSource::new(r"C:\src\a.txt").unwrap(),
        )],
        TransferEffect::Copy,
        TargetSelector::FilesystemContainer(FilesystemContainerTarget::new(r"C:\dst").unwrap()),
        None,
    )
    .unwrap()
}

#[test]
fn canonical_indeterminate_message_encodes_to_golden_bytes() {
    let message = v1::OperationResultEnvelope {
        correlation_id: CORRELATION.to_owned(),
        outcome: v1::OperationOutcome::Indeterminate as i32,
        detail: None,
        evidence: vec![],
    };
    assert_eq!(hex::encode(&message.encode_to_vec()), RESULT_HEX);
}

#[test]
fn domain_indeterminate_result_encodes_to_golden_bytes() {
    let result = OperationResult::indeterminate(CorrelationId::parse(CORRELATION).unwrap(), vec![]);
    assert_eq!(
        hex::encode(&operation_result_to_proto(&result).encode_to_vec()),
        RESULT_HEX
    );
}

#[test]
fn golden_result_bytes_decode_to_indeterminate() {
    let message = v1::OperationResultEnvelope::decode(hex::decode(RESULT_HEX).as_slice()).unwrap();
    let result = operation_result_from_proto(&message).unwrap();
    assert_eq!(result.correlation_id().to_string(), CORRELATION);
    assert_eq!(result.outcome(), OperationOutcome::Indeterminate);
    assert!(
        result.refusal().is_none() && result.failure().is_none() && result.evidence().is_empty()
    );
}

#[test]
fn unknown_fields_are_tolerated_on_results() {
    let bytes = hex::decode(&format!("{RESULT_HEX}{UNKNOWN_VARINT_FIELD_HEX}"));
    let message = v1::OperationResultEnvelope::decode(bytes.as_slice()).unwrap();
    assert!(message.detail.is_none() && message.evidence.is_empty());
    let result = operation_result_from_proto(&message).unwrap();
    assert_eq!(result.outcome(), OperationOutcome::Indeterminate);
    assert_eq!(
        hex::encode(&operation_result_to_proto(&result).encode_to_vec()),
        RESULT_HEX
    );
}

#[test]
fn canonical_copy_message_encodes_to_golden_bytes() {
    let message = v1::DropFilesRequest {
        correlation_id: CORRELATION.to_owned(),
        sources: vec![v1::SourceItem {
            identity: Some(v1::source_item::Identity::PhysicalFile(
                v1::PhysicalFileSource {
                    absolute_path: r"C:\src\a.txt".to_owned(),
                },
            )),
        }],
        effect: v1::TransferEffect::Copy as i32,
        target: Some(v1::TargetSelector {
            selector: Some(v1::target_selector::Selector::FilesystemContainer(
                v1::FilesystemContainerTarget {
                    absolute_path: r"C:\dst".to_owned(),
                },
            )),
        }),
        deadline: None,
    };
    assert_eq!(hex::encode(&message.encode_to_vec()), DROP_FILES_HEX);
}

#[test]
fn domain_copy_request_encodes_to_golden_bytes() {
    let message = drop_files_request_to_proto(&canonical_drop_files());
    assert_eq!(hex::encode(&message.encode_to_vec()), DROP_FILES_HEX);
}

#[test]
fn golden_copy_bytes_decode_to_request() {
    let message = v1::DropFilesRequest::decode(hex::decode(DROP_FILES_HEX).as_slice()).unwrap();
    assert_eq!(
        drop_files_request_from_proto(&message).unwrap(),
        canonical_drop_files()
    );
}

#[test]
fn unknown_fields_are_tolerated_on_requests() {
    let bytes = hex::decode(&format!("{DROP_FILES_HEX}{UNKNOWN_VARINT_FIELD_HEX}"));
    let message = v1::DropFilesRequest::decode(bytes.as_slice()).unwrap();
    assert_eq!(
        drop_files_request_from_proto(&message).unwrap(),
        canonical_drop_files()
    );
}
