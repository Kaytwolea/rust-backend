use uuid::Uuid;

/// Returns a 32-character lowercase hex UUID v7 with no hyphens.
pub fn new_id() -> String {
    Uuid::now_v7().simple().to_string()
}

pub fn is_hyphenless_uuid(value: &str) -> bool {
    value.len() == 32
        && value
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Hyphenless UUID v7: 32 lowercase hex chars with version nibble `7` at index 12.
pub fn is_hyphenless_uuid_v7(value: &str) -> bool {
    is_hyphenless_uuid(value) && value.as_bytes()[12] == b'7'
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_id_is_hyphenless_uuid_v7() {
        let id = new_id();
        assert_eq!(id.len(), 32);
        assert!(!id.contains('-'));
        assert_eq!(id.as_bytes()[12], b'7');
        assert!(is_hyphenless_uuid_v7(&id));
    }
}
