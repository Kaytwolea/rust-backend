use std::collections::BTreeMap;

use serde_json::{json, Value};

use crate::error::{AppError, AppResult};

#[derive(Debug, Default, Clone)]
pub struct FieldErrors {
    fields: BTreeMap<String, Vec<String>>,
}

impl FieldErrors {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, field: impl Into<String>, message: impl Into<String>) {
        self.fields
            .entry(field.into())
            .or_default()
            .push(message.into());
    }

    pub fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }

    pub fn into_json(self) -> Value {
        json!(self.fields)
    }

    pub fn into_error(self) -> AppError {
        AppError::FieldValidation(self.into_json())
    }
}

pub fn finish(errors: FieldErrors) -> AppResult<()> {
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.into_error())
    }
}

pub fn require_email(raw: &str) -> AppResult<String> {
    let mut errors = FieldErrors::new();
    match validate_email(raw) {
        Ok(email) => Ok(email),
        Err(message) => {
            errors.add("email", message);
            Err(errors.into_error())
        }
    }
}

pub fn require_phone(raw: &str) -> AppResult<String> {
    let mut errors = FieldErrors::new();
    match validate_phone(raw) {
        Ok(phone) => Ok(phone),
        Err(message) => {
            errors.add("phone", message);
            Err(errors.into_error())
        }
    }
}

pub fn validate_email(raw: &str) -> Result<String, String> {
    let email = raw.trim().to_ascii_lowercase();
    if email.len() < 5 || !email.contains('@') || !email.contains('.') {
        Err("invalid email address".to_string())
    } else {
        Ok(email)
    }
}

pub fn validate_phone(raw: &str) -> Result<String, String> {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '+')
        .collect();
    if cleaned.len() < 10 || cleaned.len() > 16 {
        Err("invalid phone number (expected 10-16 characters, e.g. +2348012345678)".to_string())
    } else {
        Ok(cleaned)
    }
}

pub fn validate_bvn(raw: &str) -> Result<String, String> {
    let bvn = raw.trim();
    if bvn.len() == 11 && bvn.chars().all(|c| c.is_ascii_digit()) {
        Ok(bvn.to_string())
    } else {
        Err("BVN must be exactly 11 numeric digits".to_string())
    }
}

pub fn validate_otp_code(raw: &str) -> Result<String, String> {
    let code = raw.trim();
    if code.len() == 6 && code.chars().all(|c| c.is_ascii_digit()) {
        Ok(code.to_string())
    } else {
        Err("OTP code must be exactly 6 numeric digits".to_string())
    }
}

pub fn validate_amount_kobo(amount_kobo: i64) -> Result<i64, String> {
    if amount_kobo > 0 {
        Ok(amount_kobo)
    } else {
        Err("amount_kobo must be greater than zero".to_string())
    }
}

pub fn validate_bank_code(raw: &str) -> Result<String, String> {
    let code = raw.trim();
    if (3..=6).contains(&code.len()) && code.chars().all(|c| c.is_ascii_digit()) {
        Ok(code.to_string())
    } else {
        Err("bank_code must be 3 to 6 numeric digits".to_string())
    }
}

pub fn validate_account_number(raw: &str) -> Result<String, String> {
    let account = raw.trim();
    if account.len() == 10 && account.chars().all(|c| c.is_ascii_digit()) {
        Ok(account.to_string())
    } else {
        Err("account_number must be exactly 10 numeric digits".to_string())
    }
}

pub fn validate_non_empty(field: &str, raw: &str) -> Result<String, String> {
    let value = raw.trim();
    if value.is_empty() {
        Err(format!("{field} is required"))
    } else {
        Ok(value.to_string())
    }
}

pub fn field_error(field: &str, message: impl Into<String>) -> AppError {
    let mut errors = FieldErrors::new();
    errors.add(field, message);
    errors.into_error()
}

pub fn errors_from_serde_message(message: &str) -> Value {
    if let Some(field) = extract_missing_field(message) {
        json!({ field.clone(): [format!("missing field `{field}`")] })
    } else if let Some(field) = extract_invalid_field(message) {
        json!({ field: [message] })
    } else {
        json!({ "body": [message] })
    }
}

fn extract_missing_field(message: &str) -> Option<String> {
    let marker = "missing field `";
    let start = message.find(marker)? + marker.len();
    let rest = &message[start..];
    let end = rest.find('`')?;
    Some(rest[..end].to_string())
}

fn extract_invalid_field(message: &str) -> Option<String> {
    // serde_json path errors often look like: `invalid type: ..., expected ... at line ...`
    // Axum may include the field name in `Failed to deserialize ... field`.
    for field in [
        "email",
        "phone",
        "code",
        "purpose",
        "bvn",
        "asset",
        "network",
        "amount",
        "crypto_amount",
        "bank_code",
        "account_number",
        "amount_kobo",
        "narration",
        "idempotency_key",
        "provider_event_id",
    ] {
        if message.contains(field) {
            return Some(field.to_string());
        }
    }
    None
}
