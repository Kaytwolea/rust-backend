use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BankInfo {
    pub code: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedBankAccount {
    pub bank_code: String,
    pub bank_name: String,
    pub account_number: String,
    pub account_name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PayoutStatus {
    Pending,
    Processing,
    Settled,
    FailedReversed,
}

impl PayoutStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Processing => "processing",
            Self::Settled => "settled",
            Self::FailedReversed => "failed_reversed",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BankPayout {
    pub id: String,
    pub user_id: String,
    pub idempotency_key: String,
    pub bank_code: String,
    pub bank_name: String,
    pub account_number: String,
    pub account_name: String,
    pub amount_kobo: i64,
    pub amount_ngn: String,
    pub narration: String,
    pub status: String,
    pub provider_reference: Option<String>,
    pub failure_reason: Option<String>,
    pub debit_ledger_tx_id: String,
    pub reversal_ledger_tx_id: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PayoutWebhookStatus {
    Settled,
    Failed,
}

/// Normalized webhook event produced by a BankPayoutProvider after verifying signature.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BankPayoutWebhookEvent {
    pub provider_event_id: String,
    pub provider_reference: String,
    pub status: PayoutWebhookStatus,
    pub failure_reason: Option<String>,
}
