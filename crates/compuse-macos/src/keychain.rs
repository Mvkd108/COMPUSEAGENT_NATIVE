use std::io;

use ring::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use ring::rand::{SecureRandom, SystemRandom};
use security_framework::base::Error;
use security_framework::os::macos::keychain::SecKeychain;

const MAGIC: &[u8] = b"COMPUSE-KEYCHAIN-V1\n";
const SERVICE: &str = "io.github.mvkd108.compuse.storage";
const ACCOUNT: &str = "aes-256-gcm-v1";
const ITEM_NOT_FOUND: i32 = -25300;
const DUPLICATE_ITEM: i32 = -25299;

fn keychain_error(error: Error) -> io::Error {
    io::Error::other(format!(
        "macOS Keychain operation failed (OSStatus {})",
        error.code()
    ))
}

fn aead_key(bytes: &[u8]) -> io::Result<LessSafeKey> {
    UnboundKey::new(&AES_256_GCM, bytes)
        .map(LessSafeKey::new)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid storage key"))
}

fn storage_key(create: bool) -> io::Result<LessSafeKey> {
    let keychain = SecKeychain::default().map_err(keychain_error)?;
    match keychain.find_generic_password(SERVICE, ACCOUNT) {
        Ok((password, _)) => return aead_key(password.as_ref()),
        Err(error) if create && error.code() == ITEM_NOT_FOUND => {}
        Err(error) => return Err(keychain_error(error)),
    }
    let mut bytes = [0; 32];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| io::Error::other("could not generate a storage key"))?;
    match keychain.add_generic_password(SERVICE, ACCOUNT, &bytes) {
        Ok(()) => aead_key(&bytes),
        Err(error) if error.code() == DUPLICATE_ITEM => {
            let (password, _) = keychain
                .find_generic_password(SERVICE, ACCOUNT)
                .map_err(keychain_error)?;
            aead_key(password.as_ref())
        }
        Err(error) => Err(keychain_error(error)),
    }
}

pub fn is_sealed(data: &[u8]) -> bool {
    data.starts_with(MAGIC)
}

pub fn seal(plaintext: &[u8], purpose: &[u8]) -> io::Result<Vec<u8>> {
    seal_with(&storage_key(true)?, plaintext, purpose)
}

fn seal_with(key: &LessSafeKey, plaintext: &[u8], purpose: &[u8]) -> io::Result<Vec<u8>> {
    let mut nonce = [0; NONCE_LEN];
    SystemRandom::new()
        .fill(&mut nonce)
        .map_err(|_| io::Error::other("could not generate an encryption nonce"))?;
    let mut envelope = Vec::with_capacity(MAGIC.len() + NONCE_LEN + plaintext.len() + 16);
    envelope.extend_from_slice(MAGIC);
    envelope.extend_from_slice(&nonce);
    let mut cipher = plaintext.to_vec();
    key.seal_in_place_append_tag(
        Nonce::assume_unique_for_key(nonce),
        Aad::from(purpose),
        &mut cipher,
    )
    .map_err(|_| io::Error::other("could not encrypt storage data"))?;
    envelope.extend_from_slice(&cipher);
    Ok(envelope)
}

pub fn unseal(data: &[u8], purpose: &[u8]) -> io::Result<Vec<u8>> {
    let Some(envelope) = data.strip_prefix(MAGIC) else {
        return Ok(data.to_vec());
    };
    open_with(&storage_key(false)?, envelope, purpose)
}

fn open_with(key: &LessSafeKey, envelope: &[u8], purpose: &[u8]) -> io::Result<Vec<u8>> {
    let (nonce, cipher) = envelope
        .split_first_chunk::<NONCE_LEN>()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "truncated storage envelope"))?;
    let mut plaintext = cipher.to_vec();
    let length = key
        .open_in_place(
            Nonce::assume_unique_for_key(*nonce),
            Aad::from(purpose),
            &mut plaintext,
        )
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "storage authentication failed"))?
        .len();
    plaintext.truncate(length);
    Ok(plaintext)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_authenticates_payload_and_purpose() {
        let key = aead_key(&[19; 32]).unwrap();
        let plain = b"synthetic fixture";
        let mut sealed = seal_with(&key, plain, b"config").unwrap();
        let raw = sealed.strip_prefix(MAGIC).unwrap();
        assert_ne!(raw, plain);
        assert_eq!(open_with(&key, raw, b"config").unwrap(), plain);
        assert!(open_with(&key, raw, b"world").is_err());
        *sealed.last_mut().unwrap() ^= 1;
        assert!(open_with(&key, &sealed[MAGIC.len()..], b"config").is_err());
        assert_eq!(unseal(plain, b"config").unwrap(), plain);
    }
}
