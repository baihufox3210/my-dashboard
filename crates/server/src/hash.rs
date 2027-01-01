use sha2::{Digest, Sha256};

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn sha256(bytes: impl AsRef<[u8]>, length: usize) -> String {
    hex(&Sha256::digest(bytes)[..length])
}

pub fn short(bytes: impl AsRef<[u8]>) -> String {
    sha256(bytes, 6)
}
