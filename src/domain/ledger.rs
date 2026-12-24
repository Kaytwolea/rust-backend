use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

pub const SYS_CRYPTO_OFFRAMP_CLEARING: &str = "sys:crypto_offramp_clearing";
pub const SYS_BANK_PAYOUT_CLEARING: &str = "sys:bank_payout_clearing";

pub fn user_ngn_account_id(user_id: &str) -> String {
    format!("user:{user_id}:ngn")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LedgerTxType {
    CryptoDepositCredit,
    BankPayoutDebit,
    BankPayoutReversal,
}

impl LedgerTxType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CryptoDepositCredit => "crypto_deposit_credit",
            Self::BankPayoutDebit => "bank_payout_debit",
            Self::BankPayoutReversal => "bank_payout_reversal",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LedgerEntryView {
    pub entry_id: String,
    pub transaction_id: String,
    pub tx_type: String,
    pub direction: String,
    pub amount_kobo: i64,
    pub amount_ngn: String,
    pub reference: String,
    pub description: String,
    pub created_at: DateTime<Utc>,
}
