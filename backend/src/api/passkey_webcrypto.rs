//! WebCrypto-backed signature verification for passkey assertions.
//!
//! This path is compiled only with the `webcrypto` feature. It exists so the
//! platform crypto implementation can be compared against the `RustCrypto` path
//! before it becomes the default.

use worker::Result;
use worker::js_sys::{self, Object, Uint8Array};
use worker::wasm_bindgen::{JsCast, JsValue};
use worker::wasm_bindgen_futures::JsFuture;
use worker::web_sys::{Crypto, CryptoKey, SubtleCrypto};

use crate::utils::rust_err;

/// Signature algorithms accepted from passkey credentials.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Algorithm {
    /// ECDSA over P-256 with SHA-256.
    Es256,
    /// Ed25519.
    EdDsa,
}

/// Verifies a `WebAuthn` signature with the Workers `WebCrypto` implementation.
///
/// `message` is `authenticatorData || SHA-256(clientDataJSON)`, which is the
/// payload `WebAuthn` signs. `WebCrypto` hashes that payload again as part of the
/// ECDSA algorithm, matching the `WebAuthn` and `RustCrypto` behavior.
pub(crate) async fn verify(
    algorithm: Algorithm,
    public_key: &[u8],
    message: &[u8],
    signature: &[u8],
) -> Result<()> {
    let (name, named_curve, verify_hash, signature) = match algorithm {
        Algorithm::Es256 => (
            "ECDSA",
            Some("P-256"),
            Some("SHA-256"),
            der_signature_to_raw(signature)?.to_vec(),
        ),
        Algorithm::EdDsa => ("Ed25519", None, None, signature.to_vec()),
    };

    let subtle = subtle_crypto()?;
    let import_algorithm = algorithm_object(name, named_curve, None)?;
    let verify_algorithm = algorithm_object(name, None, verify_hash)?;

    let usages: JsValue = js_sys::Array::of1(&JsValue::from_str("verify")).into();
    let key_data = js_bytes(public_key)?;
    let key = JsFuture::from(
        subtle
            .import_key_with_object("raw", &key_data, &import_algorithm, false, &usages)
            .map_err(|err| rust_err(format!("failed to import passkey key: {err:?}")))?,
    )
    .await
    .map_err(|err| rust_err(format!("failed to import passkey key: {err:?}")))?;
    let key: CryptoKey = key.unchecked_into();

    let signature_data = js_bytes(&signature)?;
    let message_data = js_bytes(message)?;
    let verified = JsFuture::from(
        subtle
            .verify_with_object_and_buffer_source_and_buffer_source(
                &verify_algorithm,
                &key,
                &signature_data,
                &message_data,
            )
            .map_err(|err| rust_err(format!("signature verification failed: {err:?}")))?,
    )
    .await
    .map_err(|err| rust_err(format!("signature verification failed: {err:?}")))?;

    if verified.as_bool() == Some(true) {
        Ok(())
    } else {
        Err(rust_err("signature verification failed"))
    }
}

fn subtle_crypto() -> Result<SubtleCrypto> {
    let crypto = js_sys::Reflect::get(&js_sys::global(), &JsValue::from_str("crypto"))
        .map_err(|err| rust_err(format!("crypto unavailable: {err:?}")))?;
    let crypto: Crypto = crypto.unchecked_into();
    Ok(crypto.subtle())
}

fn algorithm_object(name: &str, named_curve: Option<&str>, hash: Option<&str>) -> Result<Object> {
    let algorithm = Object::new();
    set(&algorithm, "name", &JsValue::from_str(name))?;
    if let Some(named_curve) = named_curve {
        set(&algorithm, "namedCurve", &JsValue::from_str(named_curve))?;
    }
    if let Some(hash) = hash {
        set(&algorithm, "hash", &JsValue::from_str(hash))?;
    }
    Ok(algorithm)
}

fn set(target: &Object, key: &str, value: &JsValue) -> Result<()> {
    js_sys::Reflect::set(target, &JsValue::from_str(key), value)
        .map(|_| ())
        .map_err(|err| rust_err(format!("failed to build WebCrypto algorithm: {err:?}")))
}

fn js_bytes(bytes: &[u8]) -> Result<Object> {
    let len = u32::try_from(bytes.len()).map_err(|_| rust_err("buffer is too large"))?;
    let array = Uint8Array::new_with_length(len);
    array.copy_from(bytes);
    Ok(array.unchecked_into())
}

/// Converts a DER-encoded ECDSA signature to the raw `r || s` form `WebCrypto`
/// expects, left-padding each 32-byte scalar.
fn der_signature_to_raw(signature: &[u8]) -> Result<[u8; 64]> {
    let mut reader = DerReader::new(signature);
    reader.expect(0x30)?;
    let sequence_len = reader.read_length()?;
    if sequence_len != reader.remaining() {
        return Err(rust_err("invalid DER signature length"));
    }

    let r = reader.read_integer()?;
    let s = reader.read_integer()?;
    if !reader.is_empty() {
        return Err(rust_err("trailing bytes in DER signature"));
    }

    let mut raw = [0u8; 64];
    write_scalar(r, &mut raw[..32])?;
    write_scalar(s, &mut raw[32..])?;
    Ok(raw)
}

struct DerReader<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> DerReader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    fn is_empty(&self) -> bool {
        self.offset == self.bytes.len()
    }

    fn remaining(&self) -> usize {
        self.bytes.len() - self.offset
    }

    fn read_byte(&mut self) -> Result<u8> {
        let byte = self
            .bytes
            .get(self.offset)
            .copied()
            .ok_or_else(|| rust_err("truncated DER signature"))?;
        self.offset += 1;
        Ok(byte)
    }

    fn expect(&mut self, expected: u8) -> Result<()> {
        if self.read_byte()? == expected {
            Ok(())
        } else {
            Err(rust_err("unexpected DER tag"))
        }
    }

    fn read_length(&mut self) -> Result<usize> {
        let first = self.read_byte()?;
        if first & 0x80 == 0 {
            return Ok(usize::from(first));
        }

        let count = usize::from(first & 0x7f);
        if count == 0 || count > 2 {
            return Err(rust_err("unsupported DER length"));
        }

        let mut length = 0usize;
        for _ in 0..count {
            length = (length << 8) | usize::from(self.read_byte()?);
        }
        if length > self.remaining() {
            return Err(rust_err("truncated DER signature"));
        }
        Ok(length)
    }

    fn read_integer(&mut self) -> Result<&'a [u8]> {
        self.expect(0x02)?;
        let length = self.read_length()?;
        if length == 0 || length > 33 {
            return Err(rust_err("invalid DER integer length"));
        }
        if length > self.remaining() {
            return Err(rust_err("truncated DER signature"));
        }

        let bytes = &self.bytes[self.offset..self.offset + length];
        self.offset += length;

        if bytes[0] & 0x80 != 0 {
            return Err(rust_err("negative DER integer"));
        }
        if length > 1 && bytes[0] == 0 && bytes[1] & 0x80 == 0 {
            return Err(rust_err("non-minimal DER integer"));
        }

        let bytes = if length == 33 {
            if bytes[0] != 0 {
                return Err(rust_err("invalid DER integer padding"));
            }
            &bytes[1..]
        } else {
            bytes
        };
        if bytes.len() > 32 {
            return Err(rust_err("DER integer is too large"));
        }
        Ok(bytes)
    }
}

fn write_scalar(value: &[u8], out: &mut [u8]) -> Result<()> {
    if value.len() > out.len() {
        return Err(rust_err("ECDSA scalar is too large"));
    }
    let start = out.len() - value.len();
    out[start..].copy_from_slice(value);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_a_minimal_signature() -> Result<()> {
        let der = [0x30, 0x06, 0x02, 0x01, 0x01, 0x02, 0x01, 0x02];
        let raw = der_signature_to_raw(&der)?;
        assert!(raw[..31].iter().all(|byte| *byte == 0));
        assert_eq!(raw[31], 1);
        assert!(raw[32..63].iter().all(|byte| *byte == 0));
        assert_eq!(raw[63], 2);
        Ok(())
    }

    #[test]
    fn strips_the_high_bit_padding() -> Result<()> {
        let mut der = vec![0x30, 0x26, 0x02, 0x21, 0x00];
        der.extend_from_slice(&[0x80; 32]);
        der.extend_from_slice(&[0x02, 0x01, 0x01]);

        let raw = der_signature_to_raw(&der)?;
        assert_eq!(&raw[..32], &[0x80; 32]);
        assert_eq!(raw[63], 1);
        Ok(())
    }

    #[test]
    fn rejects_negative_integers() {
        let der = [0x30, 0x06, 0x02, 0x01, 0x80, 0x02, 0x01, 0x01];
        assert!(der_signature_to_raw(&der).is_err());
    }

    #[test]
    fn rejects_non_minimal_integers() {
        let der = [0x30, 0x07, 0x02, 0x02, 0x00, 0x01, 0x02, 0x01, 0x01];
        assert!(der_signature_to_raw(&der).is_err());
    }

    #[test]
    fn rejects_trailing_bytes() {
        let der = [0x30, 0x06, 0x02, 0x01, 0x01, 0x02, 0x01, 0x02, 0x00];
        assert!(der_signature_to_raw(&der).is_err());
    }
}
