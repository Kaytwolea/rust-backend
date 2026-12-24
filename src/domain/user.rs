use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OtpPurpose {
    EmailVerification,
    PhoneVerification,
}

impl OtpPurpose {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::EmailVerification => "email_verification",
            Self::PhoneVerification => "phone_verification",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub id: String,
    pub email: String,
    pub phone: String,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub middle_name: Option<String>,
    pub date_of_birth: Option<String>,
    pub gender: Option<String>,
    pub status: String,
    pub email_verified: bool,
    pub phone_verified: bool,
    pub kyc_verified: bool,
    pub last_login_at: Option<DateTime<Utc>>,
    pub email_verified_at: Option<DateTime<Utc>>,
    pub phone_verified_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KycProfile {
    pub id: String,
    pub user_id: String,
    pub bvn_last4: String,
    pub first_name: String,
    pub last_name: String,
    pub middle_name: Option<String>,
    pub date_of_birth: String,
    pub phone_number: String,
    pub gender: String,
    pub provider_reference: String,
    pub verified_at: DateTime<Utc>,
}

impl KycProfile {
    pub fn full_name(&self) -> String {
        match &self.middle_name {
            Some(m) if !m.trim().is_empty() => {
                format!("{} {} {}", self.first_name, m.trim(), self.last_name)
            }
            _ => format!("{} {}", self.first_name, self.last_name),
        }
    }
}
