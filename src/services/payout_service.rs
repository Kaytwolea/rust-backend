use crate::{
    domain::payout::{BankInfo, BankPayout, PayoutWebhookStatus, ResolvedBankAccount},
    error::{AppError, AppResult},
    providers::{traits::BankTransferRequest, ProviderRegistry},
    repo::{
        payout_repo::{NewPayoutParams, PayoutRepo},
        user_repo::UserRepo,
    },
};

#[derive(Clone)]
pub struct PayoutService {
    users: UserRepo,
    payouts: PayoutRepo,
    providers: ProviderRegistry,
}

impl PayoutService {
    pub fn new(users: UserRepo, payouts: PayoutRepo, providers: ProviderRegistry) -> Self {
        Self {
            users,
            payouts,
            providers,
        }
    }

    pub async fn list_banks(&self) -> AppResult<Vec<BankInfo>> {
        self.providers.bank_payout.default()?.list_banks().await
    }

    pub async fn resolve_account(
        &self,
        bank_code: &str,
        account_number: &str,
    ) -> AppResult<ResolvedBankAccount> {
        self.providers
            .bank_payout
            .default()?
            .resolve_account(bank_code, account_number)
            .await
    }

    pub async fn initiate_payout(
        &self,
        user_id: &str,
        idempotency_key: &str,
        bank_code: &str,
        account_number: &str,
        amount_kobo: i64,
        narration: Option<String>,
    ) -> AppResult<(BankPayout, bool)> {
        let user = self
            .users
            .find_by_id(user_id)
            .await?
            .ok_or_else(|| AppError::NotFound("user not found".to_string()))?;

        if !user.kyc_verified {
            return Err(AppError::KycRequired(
                "complete BVN verification before initiating NGN bank payouts".to_string(),
            ));
        }

        let idem = idempotency_key.trim();
        if idem.is_empty() {
            return Err(AppError::Validation(
                "idempotency_key is required".to_string(),
            ));
        }
        if amount_kobo < 100 {
            return Err(AppError::Validation(
                "minimum payout amount is 100 kobo (1.00 NGN)".to_string(),
            ));
        }

        let resolved = self
            .providers
            .bank_payout
            .default()?
            .resolve_account(bank_code, account_number)
            .await?;

        let narration_str = narration
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "NGN Bank Payout".to_string());

        let (payout, already_existed) = self
            .payouts
            .create_and_debit(NewPayoutParams {
                user_id,
                idempotency_key: idem,
                bank_code: &resolved.bank_code,
                bank_name: &resolved.bank_name,
                account_number: &resolved.account_number,
                account_name: &resolved.account_name,
                amount_kobo,
                narration: &narration_str,
            })
            .await?;

        if already_existed {
            return Ok((payout, true));
        }

        let transfer_res = match self.providers.bank_payout.default() {
            Ok(driver) => {
                driver
                    .initiate_transfer(BankTransferRequest {
                        idempotency_key: payout.idempotency_key.clone(),
                        bank_code: payout.bank_code.clone(),
                        account_number: payout.account_number.clone(),
                        account_name: payout.account_name.clone(),
                        amount_kobo: payout.amount_kobo,
                        narration: payout.narration.clone(),
                    })
                    .await
            }
            Err(err) => Err(err),
        };

        match transfer_res {
            Ok(initiated) => {
                let updated = self
                    .payouts
                    .mark_processing(&payout.id, &initiated.provider_reference)
                    .await?;
                Ok((updated, false))
            }
            Err(err) => {
                let _ = self
                    .payouts
                    .mark_failed_and_reverse_by_id(&payout.id, &err.to_string())
                    .await;
                Err(AppError::Provider(err.to_string()))
            }
        }
    }

    pub async fn get_payout(&self, user_id: &str, payout_id: &str) -> AppResult<BankPayout> {
        let payout = self
            .payouts
            .find_by_id(payout_id)
            .await?
            .ok_or_else(|| AppError::NotFound("payout not found".to_string()))?;

        if payout.user_id != user_id {
            return Err(AppError::Forbidden(
                "you do not have access to this payout".to_string(),
            ));
        }
        Ok(payout)
    }

    pub async fn list_user_payouts(&self, user_id: &str) -> AppResult<Vec<BankPayout>> {
        self.payouts.list_user_payouts(user_id, 50).await
    }

    pub async fn handle_webhook(&self, signature: &str, payload: &[u8]) -> AppResult<BankPayout> {
        let event = self
            .providers
            .bank_payout
            .default()?
            .verify_and_parse_webhook(signature, payload)?;

        match event.status {
            PayoutWebhookStatus::Settled => {
                self.payouts
                    .settle_by_provider_ref(&event.provider_reference)
                    .await
            }
            PayoutWebhookStatus::Failed => {
                let reason = event
                    .failure_reason
                    .unwrap_or_else(|| "bank transfer rejected by recipient bank".to_string());
                self.payouts
                    .fail_and_reverse_by_provider_ref(&event.provider_reference, &reason)
                    .await
            }
        }
    }
}
