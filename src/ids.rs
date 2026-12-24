use uuid::Uuid;

/// Returns a 32-character lowercase hex UUID with no hyphens.
pub fn new_id() -> String {
    Uuid::new_v4().simple().to_string()
}

pub fn is_hyphenless_uuid(value: &str) -> bool {
    value.len() == 32
        && value
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_id_is_32_lowercase_hex_chars() {
        let id = new_id();
        assert_eq!(id.len(), 32);
        assert!(!id.contains('-'));
        assert!(is_hyphenless_uuid(&id));
    }
}
