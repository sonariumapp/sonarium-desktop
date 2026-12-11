use ed25519_dalek::{Signature, Verifier, VerifyingKey};

fn decode_hex(input: &str) -> Result<Vec<u8>, String> {
    let trimmed = input.trim();
    if trimmed.len() % 2 != 0 {
        return Err("hex input has an odd length".to_string());
    }
    let mut out = Vec::with_capacity(trimmed.len() / 2);
    let bytes = trimmed.as_bytes();
    for pair in bytes.chunks_exact(2) {
        let hi = (pair[0] as char)
            .to_digit(16)
            .ok_or_else(|| "hex input contains a non-hex character".to_string())?;
        let lo = (pair[1] as char)
            .to_digit(16)
            .ok_or_else(|| "hex input contains a non-hex character".to_string())?;
        out.push((hi * 16 + lo) as u8);
    }
    Ok(out)
}

/// Verify an ed25519 signature over the raw registry bytes.
///
/// The app pins the public key, so this only needs to answer "did the registry
/// owner sign these exact bytes". A bad signature returns `false`; malformed
/// input returns an error so the caller can tell a broken response apart from
/// a tampered one.
#[tauri::command]
#[specta::specta]
pub fn verify_registry_signature(
    payload: String,
    signature: String,
    public_key: String,
) -> Result<bool, String> {
    let key_bytes = decode_hex(&public_key)?;
    let key_array: [u8; 32] = key_bytes
        .try_into()
        .map_err(|_| "registry public key must be 32 bytes".to_string())?;
    let verifying_key = VerifyingKey::from_bytes(&key_array)
        .map_err(|_| "registry public key is not a valid ed25519 key".to_string())?;

    let signature_bytes = decode_hex(&signature)?;
    let signature_array: [u8; 64] = signature_bytes
        .try_into()
        .map_err(|_| "registry signature must be 64 bytes".to_string())?;
    let signature = Signature::from_bytes(&signature_array);

    Ok(verifying_key
        .verify(payload.as_bytes(), &signature)
        .is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    const SEED: [u8; 32] = [7u8; 32];

    fn sign(payload: &str) -> (String, String) {
        let signing_key = SigningKey::from_bytes(&SEED);
        let verifying_key = signing_key.verifying_key();
        let signature = signing_key.sign(payload.as_bytes());
        (
            hex(signature.to_bytes().as_slice()),
            hex(verifying_key.to_bytes().as_slice()),
        )
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn accepts_a_valid_signature() {
        let payload = r#"{"version":1,"plugins":[]}"#;
        let (signature, public_key) = sign(payload);
        assert!(verify_registry_signature(
            payload.to_string(),
            signature,
            public_key
        )
        .unwrap());
    }

    #[test]
    fn rejects_tampered_payload() {
        let payload = r#"{"version":1,"plugins":[]}"#;
        let (signature, public_key) = sign(payload);
        assert!(!verify_registry_signature(
            r#"{"version":1,"plugins":[{"id":"evil"}]}"#.to_string(),
            signature,
            public_key
        )
        .unwrap());
    }

    #[test]
    fn rejects_a_wrong_key() {
        let payload = r#"{"version":1}"#;
        let (signature, _) = sign(payload);
        let other = SigningKey::from_bytes(&[9u8; 32]).verifying_key();
        assert!(!verify_registry_signature(
            payload.to_string(),
            signature,
            hex(other.to_bytes().as_slice())
        )
        .unwrap());
    }

    #[test]
    fn rejects_malformed_input() {
        assert!(verify_registry_signature(
            "{}".to_string(),
            "zz".to_string(),
            "00".repeat(32)
        )
        .is_err());
        assert!(verify_registry_signature(
            "{}".to_string(),
            "00".repeat(64),
            "00".repeat(31)
        )
        .is_err());
    }
}
