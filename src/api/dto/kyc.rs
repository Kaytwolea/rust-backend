use serde::{Deserialize, Serialize};

use crate::domain::user::KycProfile;

#[derive(Debug, Deserialize)]
pub struct SubmitBvnRequest {
    pub bvn: String,
}

#[derive(Debug, Serialize)]
pub struct KycProfileResponse {
    pub verified: bool,
    pub full_name: String,
    pub profile: KycProfile,
}
