#![allow(unsafe_code)]

use std::io;
use std::ptr::null_mut;

use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};

const ENVELOPE_MAGIC: &[u8] = b"COMPUSE-DPAPI-V1\n";

struct LocalBlob(CRYPT_INTEGER_BLOB);

impl Drop for LocalBlob {
    fn drop(&mut self) {
        if !self.0.pbData.is_null() {
            unsafe {
                let _ = LocalFree(Some(HLOCAL(self.0.pbData.cast())));
            }
            self.0.pbData = null_mut();
            self.0.cbData = 0;
        }
    }
}

pub fn is_sealed(data: &[u8]) -> bool {
    data.starts_with(ENVELOPE_MAGIC)
}

pub fn seal(plaintext: &[u8], entropy: &[u8]) -> io::Result<Vec<u8>> {
    let cb_in = u32::try_from(plaintext.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "plaintext exceeds 4 GiB"))?;
    let cb_entropy = u32::try_from(entropy.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "entropy exceeds 4 GiB"))?;

    let input = CRYPT_INTEGER_BLOB {
        cbData: cb_in,
        pbData: plaintext.as_ptr().cast_mut(),
    };
    let entropy_blob = CRYPT_INTEGER_BLOB {
        cbData: cb_entropy,
        pbData: entropy.as_ptr().cast_mut(),
    };
    let entropy_ptr = if entropy.is_empty() {
        None
    } else {
        Some(&entropy_blob as *const CRYPT_INTEGER_BLOB)
    };
    let mut output = LocalBlob(CRYPT_INTEGER_BLOB::default());

    unsafe {
        CryptProtectData(
            &input,
            None,
            entropy_ptr,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output.0,
        )
        .map_err(|error| io::Error::other(format!("DPAPI CryptProtectData failed: {error}")))?;
    }

    let cipher = unsafe {
        std::slice::from_raw_parts(
            output.0.pbData,
            usize::try_from(output.0.cbData).unwrap_or(0),
        )
    };
    let mut sealed = Vec::with_capacity(ENVELOPE_MAGIC.len() + cipher.len());
    sealed.extend_from_slice(ENVELOPE_MAGIC);
    sealed.extend_from_slice(cipher);
    Ok(sealed)
}

pub fn unseal(data: &[u8], entropy: &[u8]) -> io::Result<Vec<u8>> {
    let Some(cipher) = data.strip_prefix(ENVELOPE_MAGIC) else {
        return Ok(data.to_vec());
    };
    let cb_in = u32::try_from(cipher.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "ciphertext exceeds 4 GiB"))?;
    let cb_entropy = u32::try_from(entropy.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "entropy exceeds 4 GiB"))?;

    let input = CRYPT_INTEGER_BLOB {
        cbData: cb_in,
        pbData: cipher.as_ptr().cast_mut(),
    };
    let entropy_blob = CRYPT_INTEGER_BLOB {
        cbData: cb_entropy,
        pbData: entropy.as_ptr().cast_mut(),
    };
    let entropy_ptr = if entropy.is_empty() {
        None
    } else {
        Some(&entropy_blob as *const CRYPT_INTEGER_BLOB)
    };
    let mut output = LocalBlob(CRYPT_INTEGER_BLOB::default());

    unsafe {
        CryptUnprotectData(
            &input,
            None,
            entropy_ptr,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output.0,
        )
        .map_err(|error| io::Error::other(format!("DPAPI CryptUnprotectData failed: {error}")))?;
    }

    let plain = unsafe {
        std::slice::from_raw_parts(
            output.0.pbData,
            usize::try_from(output.0.cbData).unwrap_or(0),
        )
    };
    Ok(plain.to_vec())
}
