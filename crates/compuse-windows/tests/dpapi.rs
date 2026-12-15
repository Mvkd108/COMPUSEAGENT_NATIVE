#![cfg(windows)]

use compuse_windows::dpapi::{is_sealed, seal, unseal};

#[test]
fn dpapi_seals_and_unseals_with_domain_entropy() {
    let plaintext = b"{\"items\":[{\"summary\":\"send deck by Friday\"}]}";
    let entropy = b"compuse.world.v1";

    let sealed = seal(plaintext, entropy).expect("DPAPI seal should succeed");
    assert!(is_sealed(&sealed));
    assert_ne!(sealed.as_slice(), plaintext);
    assert!(
        !sealed
            .windows(b"send deck".len())
            .any(|w| w == b"send deck"),
        "ciphertext must not leak plaintext"
    );

    let recovered = unseal(&sealed, entropy).expect("DPAPI unseal should succeed");
    assert_eq!(recovered.as_slice(), plaintext);

    assert!(
        unseal(&sealed, b"wrong.entropy").is_err(),
        "wrong entropy must fail decryption"
    );
}

#[test]
fn dpapi_unseal_passes_legacy_plaintext_through() {
    let legacy = b"{\"recipes\":[]}\n";
    assert!(!is_sealed(legacy));
    let out = unseal(legacy, b"compuse.recipes.v1").expect("legacy plaintext should pass through");
    assert_eq!(out.as_slice(), legacy);
}
