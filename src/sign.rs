//! Signatures that tell a process who allowed an image: ECDSA on P-256 with
//! SHA-256. The format is specified in atto-common-source
//! `contracts/v1/hot-deploy/README.md`, "Signed images".

use p256::ecdsa::signature::{Signer, Verifier};
use p256::ecdsa::{Signature, SigningKey, VerifyingKey};
use p256::pkcs8::{DecodePrivateKey, EncodePrivateKey, LineEnding};
use std::io::{Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;

fn text(sha256: &str, cohort: &str) -> String {
    format!("atto-actor-image/1\nsha256\t{sha256}\ncohort\t{cohort}\n")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn bytes(hex: &str) -> Option<Vec<u8>> {
    let digit = |b: u8| matches!(b, b'0'..=b'9' | b'a'..=b'f');
    if !hex.len().is_multiple_of(2) || !hex.bytes().all(digit) {
        return None;
    }
    (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok()).collect()
}

/// The form of a signature, not whether it is right.
pub fn is_signature(hex: &str) -> bool {
    hex.len() == 128 && bytes(hex).is_some()
}

/// Whether the owner of `public_key` signed this image for this cohort.
pub fn verify(public_key: &str, sha256: &str, cohort: &str, signature: &str) -> bool {
    let key = bytes(public_key).filter(|k| k.len() == 65).and_then(|k| VerifyingKey::from_sec1_bytes(&k).ok());
    let signature = bytes(signature).and_then(|s| Signature::from_slice(&s).ok());
    key.zip(signature).is_some_and(|(key, signature)| key.verify(text(sha256, cohort).as_bytes(), &signature).is_ok())
}

/// The private key of an operator.
pub struct Key(SigningKey);

impl Key {
    /// Writes a new key. An existing file is never replaced.
    pub fn create(path: &Path) -> Result<Self, String> {
        let failed = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
        let key = SigningKey::random(&mut p256::elliptic_curve::rand_core::OsRng);
        let pem = key.to_pkcs8_pem(LineEnding::LF).map_err(|e| failed(&e))?;
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path).map_err(|e| failed(&e))?;
        file.write_all(pem.as_bytes()).and_then(|()| file.sync_all()).map_err(|e| failed(&e))?;
        Ok(Self(key))
    }

    /// Reads a PKCS#8 key in PEM, such as `create` or `openssl genpkey` writes.
    pub fn read(path: &Path) -> Result<Self, String> {
        let failed = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
        let mut file = std::fs::File::open(path).map_err(|e| failed(&e))?;
        let mode = file.metadata().map_err(|e| failed(&e))?.permissions().mode();
        if mode & 0o077 != 0 {
            return Err(failed(&"other users can read this key; allow only its owner (chmod 600)"));
        }
        let mut pem = String::new();
        file.read_to_string(&mut pem).map_err(|e| failed(&e))?;
        SigningKey::from_pkcs8_pem(&pem).map(Self).map_err(|_| failed(&"this is not a P-256 private key in PKCS#8 PEM without a password. If LibreSSL made it, add -pkeyopt ec_param_enc:named_curve"))
    }

    /// The line for the file of trusted keys that a process reads.
    pub fn trusted_line(&self, name: &str) -> String {
        format!("p256 {} {name}", hex(self.0.verifying_key().to_encoded_point(false).as_bytes()))
    }

    pub fn sign(&self, sha256: &str, cohort: &str) -> String {
        let signature: Signature = self.0.sign(text(sha256, cohort).as_bytes());
        hex(&signature.to_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Copied from atto-common-source contracts/v1/hot-deploy.
    const VECTORS: &str = include_str!("../tests/image-signature-vectors-v1.txt");

    #[test]
    fn the_shared_vectors_hold() {
        let rows: Vec<Vec<&str>> = VECTORS.lines().filter(|l| !l.starts_with('#')).map(|l| l.split(' ').collect()).collect();
        assert_eq!(rows.len(), 24);
        for row in rows {
            let [name, key, cohort, sha256, signature, accepted] = row[..] else { panic!("{row:?}") };
            let cohort = String::from_utf8(bytes(cohort).unwrap()).unwrap();
            assert_eq!(verify(key, sha256, &cohort, signature), accepted == "1", "{name}");
        }
    }

    #[test]
    fn a_key_signs_for_one_image_and_one_cohort() {
        let directory = std::env::temp_dir().join(format!("atto-sign-{}", std::process::id()));
        std::fs::create_dir(&directory).unwrap();
        let path = directory.join("deploy.pem");
        let line = Key::create(&path).unwrap().trusted_line("ann");
        assert!(Key::create(&path).is_err(), "an existing key is replaced");
        let signature = Key::read(&path).unwrap().sign(&"ab".repeat(32), "Cart");
        assert!(is_signature(&signature) && !is_signature(&signature.to_uppercase()) && !is_signature(&signature[2..]));
        let [_, public, "ann"] = line.split(' ').collect::<Vec<_>>()[..] else { panic!("{line}") };
        assert!(verify(public, &"ab".repeat(32), "Cart", &signature));
        assert!(!verify(public, &"ab".repeat(32), "Order", &signature));
        assert!(!verify(public, &"ac".repeat(32), "Cart", &signature));
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).unwrap();
        assert!(Key::read(&path).err().unwrap().contains("chmod 600"));
        std::fs::remove_dir_all(&directory).unwrap();
    }
}
