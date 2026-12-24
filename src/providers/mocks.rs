use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use chrono::{Duration, Utc};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    domain::{
        crypto::{CryptoDepositWebhookEvent, RateQuote, SupportedCryptoAsset},
        money::Kobo,
        payout::{BankInfo, BankPayoutWebhookEvent, ResolvedBankAccount},
    },
    error::{AppError, AppResult},
    providers::traits::{
        BankPayoutProvider, BankTransferInitiated, BankTransferRequest, BvnDetails, BvnProvider,
        CryptoOffRampProvider, EmailProvider, GeneratedDepositAddress, SmsProvider,
    },
};

type HmacSha256 = Hmac<Sha256>;

pub fn compute_hmac_sha256_hex(secret: &str, payload: &[u8]) -> String {
    let mut mac =
        HmacSha256::new_from_slice(secret.as_bytes()).expect("HMAC accepts keys of any length");
    mac.update(payload);
    hex::encode(mac.finalize().into_bytes())
}

fn verify_hmac_sha256_hex(secret: &str, signature: &str, payload: &[u8]) -> AppResult<()> {
    let sig_bytes = hex::decode(signature.trim())
        .map_err(|_| AppError::Unauthorized("invalid webhook signature encoding".to_string()))?;
    let mut mac =
        HmacSha256::new_from_slice(secret.as_bytes()).expect("HMAC accepts keys of any length");
    mac.update(payload);
    mac.verify_slice(&sig_bytes)
        .map_err(|_| AppError::Unauthorized("invalid webhook signature".to_string()))
}

/// Captures outbound mock OTPs so local testing and integration tests can inspect them.
#[derive(Debug, Default, Clone)]
pub struct MockNotificationStore {
    emails: Arc<RwLock<Vec<(String, String)>>>,
    sms: Arc<RwLock<Vec<(String, String)>>>,
}

impl MockNotificationStore {
    pub fn record_email(&self, to: String, code: String) {
        self.emails.write().expect("lock poisoned").push((to, code));
    }

    pub fn record_sms(&self, to: String, code: String) {
        self.sms.write().expect("lock poisoned").push((to, code));
    }

    pub fn last_email_otp(&self, to: &str) -> Option<String> {
        self.emails
            .read()
            .expect("lock poisoned")
            .iter()
            .rev()
            .find(|(addr, _)| addr.eq_ignore_ascii_case(to))
            .map(|(_, code)| code.clone())
    }

    pub fn last_sms_otp(&self, to: &str) -> Option<String> {
        self.sms
            .read()
            .expect("lock poisoned")
            .iter()
            .rev()
            .find(|(phone, _)| phone == to)
            .map(|(_, code)| code.clone())
    }
}

#[derive(Debug, Clone)]
pub struct MockEmailProvider {
    store: MockNotificationStore,
}

impl MockEmailProvider {
    pub fn new(store: MockNotificationStore) -> Self {
        Self { store }
    }
}

#[async_trait]
impl EmailProvider for MockEmailProvider {
    fn driver_name(&self) -> &'static str {
        "mock"
    }

    async fn send_otp_email(&self, to_email: &str, code: &str) -> AppResult<()> {
        tracing::info!(to_email = %to_email, otp_code = %code, "[MOCK EMAIL] Sent verification OTP");
        self.store
            .record_email(to_email.to_string(), code.to_string());
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct MockSmsProvider {
    store: MockNotificationStore,
}

impl MockSmsProvider {
    pub fn new(store: MockNotificationStore) -> Self {
        Self { store }
    }
}

#[async_trait]
impl SmsProvider for MockSmsProvider {
    fn driver_name(&self) -> &'static str {
        "mock"
    }

    async fn send_otp_sms(&self, to_phone: &str, code: &str) -> AppResult<()> {
        tracing::info!(to_phone = %to_phone, otp_code = %code, "[MOCK SMS] Sent verification OTP");
        self.store
            .record_sms(to_phone.to_string(), code.to_string());
        Ok(())
    }
}

#[derive(Debug, Default, Clone)]
pub struct MockBvnProvider;

#[async_trait]
impl BvnProvider for MockBvnProvider {
    fn driver_name(&self) -> &'static str {
        "mock"
    }

    async fn lookup_bvn(&self, bvn: &str) -> AppResult<BvnDetails> {
        lookup_mock_bvn(bvn, "mock_bvn_", "+234803555")
    }
}

/// Second mock BVN driver used to demonstrate multiple providers behind `BvnProvider`.
#[derive(Debug, Default, Clone)]
pub struct MockAltBvnProvider;

#[async_trait]
impl BvnProvider for MockAltBvnProvider {
    fn driver_name(&self) -> &'static str {
        "mock_alt"
    }

    async fn lookup_bvn(&self, bvn: &str) -> AppResult<BvnDetails> {
        lookup_mock_bvn(bvn, "mock_alt_bvn_", "+234809555")
    }
}

fn lookup_mock_bvn(bvn: &str, reference_prefix: &str, phone_prefix: &str) -> AppResult<BvnDetails> {
    if bvn.len() != 11 || !bvn.chars().all(|c| c.is_ascii_digit()) {
        return Err(AppError::Validation(
            "BVN must be exactly 11 numeric digits".to_string(),
        ));
    }

    if bvn == "00000000000" {
        return Err(AppError::NotFound(
            "BVN record not found at identity provider".to_string(),
        ));
    }

    // Deterministic realistic Nigerian KYC personas keyed off BVN hash
    let personas = [
        ("Adebayo", "Ogunleye", Some("Tunde"), "1994-05-14", "Male"),
        ("Chidinma", "Okafor", Some("Grace"), "1996-11-03", "Female"),
        ("Ibrahim", "Suleiman", Some("Musa"), "1991-02-22", "Male"),
        ("Folake", "Adeyemi", None, "1998-08-19", "Female"),
    ];
    let digest = Sha256::digest(bvn.as_bytes());
    let idx = (digest[0] as usize) % personas.len();
    let (first, last, middle, dob, gender) = personas[idx];
    let last4 = bvn[7..11].to_string();

    Ok(BvnDetails {
        bvn_last4: last4.clone(),
        first_name: first.to_string(),
        last_name: last.to_string(),
        middle_name: middle.map(str::to_string),
        date_of_birth: dob.to_string(),
        phone_number: format!("{phone_prefix}{last4}"),
        gender: gender.to_string(),
        provider_reference: format!("{reference_prefix}{}", hex::encode(&digest[..6])),
    })
}

#[derive(Debug, Clone)]
pub struct MockCryptoOffRampProvider {
    webhook_secret: String,
}

impl MockCryptoOffRampProvider {
    pub fn new(webhook_secret: String) -> Self {
        Self { webhook_secret }
    }

    fn catalog() -> Vec<(SupportedCryptoAsset, i64)> {
        // (asset metadata, rate in kobo per 1.0 full crypto unit)
        vec![
            (
                SupportedCryptoAsset {
                    asset: "USDT".to_string(),
                    network: "TRC20".to_string(),
                    display_name: "Tether (TRON / TRC-20)".to_string(),
                    min_deposit: "5.00".to_string(),
                    rate_ngn_per_unit: "1580.00".to_string(),
                },
                158_000,
            ),
            (
                SupportedCryptoAsset {
                    asset: "USDT".to_string(),
                    network: "ERC20".to_string(),
                    display_name: "Tether (Ethereum / ERC-20)".to_string(),
                    min_deposit: "10.00".to_string(),
                    rate_ngn_per_unit: "1580.00".to_string(),
                },
                158_000,
            ),
            (
                SupportedCryptoAsset {
                    asset: "USDC".to_string(),
                    network: "SOL".to_string(),
                    display_name: "USD Coin (Solana)".to_string(),
                    min_deposit: "5.00".to_string(),
                    rate_ngn_per_unit: "1578.00".to_string(),
                },
                157_800,
            ),
            (
                SupportedCryptoAsset {
                    asset: "BTC".to_string(),
                    network: "BITCOIN".to_string(),
                    display_name: "Bitcoin (BTC)".to_string(),
                    min_deposit: "0.0002".to_string(),
                    rate_ngn_per_unit: "145000000.00".to_string(),
                },
                14_500_000_000,
            ),
            (
                SupportedCryptoAsset {
                    asset: "ETH".to_string(),
                    network: "ERC20".to_string(),
                    display_name: "Ethereum (ETH)".to_string(),
                    min_deposit: "0.005".to_string(),
                    rate_ngn_per_unit: "5200000.00".to_string(),
                },
                520_000_000,
            ),
            (
                SupportedCryptoAsset {
                    asset: "SOL".to_string(),
                    network: "SOL".to_string(),
                    display_name: "Solana (SOL)".to_string(),
                    min_deposit: "0.05".to_string(),
                    rate_ngn_per_unit: "310000.00".to_string(),
                },
                31_000_000,
            ),
        ]
    }

    fn find_asset(asset: &str, network: &str) -> AppResult<(SupportedCryptoAsset, i64)> {
        let asset_u = asset.trim().to_ascii_uppercase();
        let net_u = network.trim().to_ascii_uppercase();
        Self::catalog()
            .into_iter()
            .find(|(a, _)| a.asset == asset_u && a.network == net_u)
            .ok_or_else(|| {
                AppError::Validation(format!(
                    "unsupported crypto asset/network pair: {asset_u} on {net_u}"
                ))
            })
    }

    /// Parses a positive decimal string (up to 8 fractional digits) and multiplies by kobo_per_unit
    /// using integer arithmetic (i128) to avoid floating-point rounding drift.
    pub fn convert_decimal_to_kobo(amount_str: &str, kobo_per_unit: i64) -> AppResult<i64> {
        let trimmed = amount_str.trim();
        if trimmed.is_empty() || trimmed.starts_with('-') {
            return Err(AppError::Validation(
                "crypto_amount must be a positive decimal".to_string(),
            ));
        }

        let parts: Vec<&str> = trimmed.split('.').collect();
        if parts.len() > 2 {
            return Err(AppError::Validation(
                "invalid crypto_amount format".to_string(),
            ));
        }

        let whole_str = parts[0];
        let frac_str = parts.get(1).copied().unwrap_or("");
        if whole_str.is_empty()
            || !whole_str.chars().all(|c| c.is_ascii_digit())
            || !frac_str.chars().all(|c| c.is_ascii_digit())
        {
            return Err(AppError::Validation(
                "crypto_amount must contain only digits and an optional decimal point".to_string(),
            ));
        }
        if frac_str.len() > 8 {
            return Err(AppError::Validation(
                "crypto_amount supports at most 8 decimal places".to_string(),
            ));
        }

        let scale: i128 = 100_000_000; // 1e8
        let whole: i128 = whole_str
            .parse()
            .map_err(|_| AppError::Validation("crypto_amount overflow".to_string()))?;
        let padded_frac = format!("{frac_str:0<8}");
        let frac: i128 = padded_frac
            .parse()
            .map_err(|_| AppError::Validation("crypto_amount fraction overflow".to_string()))?;

        let scaled_units = whole
            .checked_mul(scale)
            .and_then(|v| v.checked_add(frac))
            .ok_or_else(|| AppError::Validation("crypto_amount overflow".to_string()))?;

        if scaled_units <= 0 {
            return Err(AppError::Validation(
                "crypto_amount must be greater than zero".to_string(),
            ));
        }

        let kobo_i128 = scaled_units
            .checked_mul(i128::from(kobo_per_unit))
            .map(|v| v / scale)
            .ok_or_else(|| AppError::Validation("conversion amount overflow".to_string()))?;

        let kobo = i64::try_from(kobo_i128)
            .map_err(|_| AppError::Validation("converted NGN amount out of range".to_string()))?;
        if kobo <= 0 {
            return Err(AppError::Validation(
                "crypto_amount is too small to convert to NGN".to_string(),
            ));
        }
        Ok(kobo)
    }
}

#[async_trait]
impl CryptoOffRampProvider for MockCryptoOffRampProvider {
    fn driver_name(&self) -> &'static str {
        "mock"
    }

    async fn list_supported_assets(&self) -> AppResult<Vec<SupportedCryptoAsset>> {
        Ok(Self::catalog().into_iter().map(|(a, _)| a).collect())
    }

    async fn generate_deposit_address(
        &self,
        user_id: &str,
        asset: &str,
        network: &str,
    ) -> AppResult<GeneratedDepositAddress> {
        let (meta, _) = Self::find_asset(asset, network)?;
        let digest =
            Sha256::digest(format!("{user_id}:{}:{}", meta.asset, meta.network).as_bytes());
        let hex_str = hex::encode(digest);

        let address = match meta.network.as_str() {
            "TRC20" => format!("T{}", hex_str[..33].to_ascii_uppercase()),
            "ERC20" => format!("0x{}", &hex_str[..40]),
            "BITCOIN" => format!("bc1q{}", &hex_str[..38]),
            "SOL" => format!("Sol{}", &hex_str[..40]),
            _ => format!("addr_{}", &hex_str[..36]),
        };

        Ok(GeneratedDepositAddress {
            asset: meta.asset,
            network: meta.network,
            address,
            memo: None,
            provider_reference: format!("mock_addr_{}", &hex_str[..12]),
        })
    }

    async fn quote_to_ngn(
        &self,
        asset: &str,
        network: &str,
        crypto_amount: &str,
    ) -> AppResult<RateQuote> {
        let (meta, kobo_per_unit) = Self::find_asset(asset, network)?;
        let estimated_ngn_kobo = Self::convert_decimal_to_kobo(crypto_amount, kobo_per_unit)?;

        Ok(RateQuote {
            asset: meta.asset,
            network: meta.network,
            crypto_amount: crypto_amount.trim().to_string(),
            rate_ngn_per_unit: meta.rate_ngn_per_unit,
            estimated_ngn_kobo,
            estimated_ngn: Kobo(estimated_ngn_kobo).to_ngn_string(),
            expires_at: Utc::now() + Duration::seconds(120),
        })
    }

    fn verify_and_parse_webhook(
        &self,
        signature: &str,
        payload: &[u8],
    ) -> AppResult<CryptoDepositWebhookEvent> {
        verify_hmac_sha256_hex(&self.webhook_secret, signature, payload)?;
        serde_json::from_slice(payload)
            .map_err(|e| AppError::Validation(format!("invalid crypto webhook payload: {e}")))
    }
}

#[derive(Debug, Clone)]
pub struct MockBankPayoutProvider {
    webhook_secret: String,
}

impl MockBankPayoutProvider {
    pub fn new(webhook_secret: String) -> Self {
        Self { webhook_secret }
    }

    fn banks_catalog() -> Vec<BankInfo> {
        vec![
            BankInfo {
                code: "058".to_string(),
                name: "Guaranty Trust Bank (GTBank)".to_string(),
            },
            BankInfo {
                code: "044".to_string(),
                name: "Access Bank".to_string(),
            },
            BankInfo {
                code: "057".to_string(),
                name: "Zenith Bank".to_string(),
            },
            BankInfo {
                code: "011".to_string(),
                name: "First Bank of Nigeria".to_string(),
            },
            BankInfo {
                code: "033".to_string(),
                name: "United Bank for Africa (UBA)".to_string(),
            },
            BankInfo {
                code: "50211".to_string(),
                name: "Kuda Microfinance Bank".to_string(),
            },
            BankInfo {
                code: "999992".to_string(),
                name: "OPay Digital Services".to_string(),
            },
            BankInfo {
                code: "50515".to_string(),
                name: "Moniepoint Microfinance Bank".to_string(),
            },
        ]
    }
}

#[async_trait]
impl BankPayoutProvider for MockBankPayoutProvider {
    fn driver_name(&self) -> &'static str {
        "mock"
    }

    async fn list_banks(&self) -> AppResult<Vec<BankInfo>> {
        Ok(Self::banks_catalog())
    }

    async fn resolve_account(
        &self,
        bank_code: &str,
        account_number: &str,
    ) -> AppResult<ResolvedBankAccount> {
        let bank = Self::banks_catalog()
            .into_iter()
            .find(|b| b.code == bank_code.trim())
            .ok_or_else(|| AppError::Validation(format!("unknown bank_code: {bank_code}")))?;

        let acct = account_number.trim();
        if acct.len() != 10 || !acct.chars().all(|c| c.is_ascii_digit()) {
            return Err(AppError::Validation(
                "Nigerian bank account_number must be exactly 10 digits".to_string(),
            ));
        }
        if acct == "0000000000" {
            return Err(AppError::NotFound(
                "bank account could not be resolved".to_string(),
            ));
        }

        let names = [
            "TEMILOLUWA KOLAPO",
            "ADEBAYO TUNDE OGUNLEYE",
            "CHIDINMA GRACE OKAFOR",
            "IBRAHIM MUSA SULEIMAN",
        ];
        let digest = Sha256::digest(format!("{}:{}", bank.code, acct).as_bytes());
        let name = names[(digest[0] as usize) % names.len()];

        Ok(ResolvedBankAccount {
            bank_code: bank.code,
            bank_name: bank.name,
            account_number: acct.to_string(),
            account_name: name.to_string(),
        })
    }

    async fn initiate_transfer(
        &self,
        request: BankTransferRequest,
    ) -> AppResult<BankTransferInitiated> {
        let provider_ref = format!("mock_nip_{}", Uuid::new_v4().simple());
        tracing::info!(
            provider_reference = %provider_ref,
            bank_code = %request.bank_code,
            account_number = %request.account_number,
            amount_kobo = request.amount_kobo,
            "[MOCK PAYOUT] Initiated NGN bank transfer"
        );
        Ok(BankTransferInitiated {
            provider_reference: provider_ref,
            status: "processing".to_string(),
        })
    }

    fn verify_and_parse_webhook(
        &self,
        signature: &str,
        payload: &[u8],
    ) -> AppResult<BankPayoutWebhookEvent> {
        verify_hmac_sha256_hex(&self.webhook_secret, signature, payload)?;
        serde_json::from_slice(payload)
            .map_err(|e| AppError::Validation(format!("invalid payout webhook payload: {e}")))
    }
}
