use chrono::{DateTime, Utc};
use sqlx::{Row, SqlitePool};

use crate::{
    domain::user::{KycProfile, OtpPurpose, User},
    error::{AppError, AppResult},
    ids::new_id,
    providers::traits::BvnDetails,
};

const USER_COLUMNS: &str = "id, email, phone, first_name, last_name, middle_name, date_of_birth, gender, status, email_verified, phone_verified, kyc_verified, last_login_at, email_verified_at, phone_verified_at, created_at, updated_at";

#[derive(Clone)]
pub struct UserRepo {
    pool: SqlitePool,
}

impl UserRepo {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn create_user(&self, email: &str, phone: &str) -> AppResult<User> {
        let now = Utc::now();
        let now_str = now.to_rfc3339();
        let user_id = new_id();
        let ledger_account_id = new_id();

        let mut tx = self.pool.begin().await?;

        let existing: Option<(String,)> =
            sqlx::query_as("SELECT id FROM users WHERE email = ? OR phone = ?")
                .bind(email)
                .bind(phone)
                .fetch_optional(&mut *tx)
                .await?;
        if existing.is_some() {
            return Err(AppError::Conflict(
                "a user with that email or phone number already exists".to_string(),
            ));
        }

        sqlx::query(
            r#"
            INSERT INTO users (
                id, email, phone, first_name, last_name, middle_name, date_of_birth, gender,
                status, email_verified, phone_verified, kyc_verified, last_login_at,
                email_verified_at, phone_verified_at, created_at, updated_at
            )
            VALUES (?, ?, ?, NULL, NULL, NULL, NULL, NULL, 'active', 0, 0, 0, NULL, NULL, NULL, ?, ?)
            "#,
        )
        .bind(&user_id)
        .bind(email)
        .bind(phone)
        .bind(&now_str)
        .bind(&now_str)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            r#"
            INSERT INTO ledger_accounts (id, user_id, account_type, currency, balance_kobo, created_at, updated_at)
            VALUES (?, ?, 'user_ngn', 'NGN', 0, ?, ?)
            "#,
        )
        .bind(&ledger_account_id)
        .bind(&user_id)
        .bind(&now_str)
        .bind(&now_str)
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok(User {
            id: user_id,
            email: email.to_string(),
            phone: phone.to_string(),
            first_name: None,
            last_name: None,
            middle_name: None,
            date_of_birth: None,
            gender: None,
            status: "active".to_string(),
            email_verified: false,
            phone_verified: false,
            kyc_verified: false,
            last_login_at: None,
            email_verified_at: None,
            phone_verified_at: None,
            created_at: now,
            updated_at: now,
        })
    }

    pub async fn find_by_id(&self, user_id: &str) -> AppResult<Option<User>> {
        let sql = format!("SELECT {USER_COLUMNS} FROM users WHERE id = ?");
        let row = sqlx::query(&sql)
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await?;

        row.map(parse_user_row).transpose()
    }

    pub async fn find_by_email(&self, email: &str) -> AppResult<Option<User>> {
        let sql = format!("SELECT {USER_COLUMNS} FROM users WHERE email = ?");
        let row = sqlx::query(&sql)
            .bind(email)
            .fetch_optional(&self.pool)
            .await?;

        row.map(parse_user_row).transpose()
    }

    pub async fn find_by_phone(&self, phone: &str) -> AppResult<Option<User>> {
        let sql = format!("SELECT {USER_COLUMNS} FROM users WHERE phone = ?");
        let row = sqlx::query(&sql)
            .bind(phone)
            .fetch_optional(&self.pool)
            .await?;

        row.map(parse_user_row).transpose()
    }

    pub async fn store_otp(
        &self,
        user_id: &str,
        purpose: OtpPurpose,
        target: &str,
        code_hash: &str,
        expires_at: DateTime<Utc>,
    ) -> AppResult<()> {
        let now = Utc::now().to_rfc3339();
        let id = new_id();

        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "UPDATE otp_codes SET consumed_at = ? WHERE user_id = ? AND purpose = ? AND consumed_at IS NULL",
        )
        .bind(&now)
        .bind(user_id)
        .bind(purpose.as_str())
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            r#"
            INSERT INTO otp_codes (id, user_id, purpose, target, code_hash, expires_at, consumed_at, created_at)
            VALUES (?, ?, ?, ?, ?, ?, NULL, ?)
            "#,
        )
        .bind(&id)
        .bind(user_id)
        .bind(purpose.as_str())
        .bind(target)
        .bind(code_hash)
        .bind(expires_at.to_rfc3339())
        .bind(&now)
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(())
    }

    pub async fn verify_and_consume_otp(
        &self,
        user_id: &str,
        purpose: OtpPurpose,
        code_hash: &str,
    ) -> AppResult<User> {
        let now = Utc::now();
        let now_str = now.to_rfc3339();

        let mut tx = self.pool.begin().await?;
        let row = sqlx::query(
            r#"
            SELECT id, code_hash, expires_at
            FROM otp_codes
            WHERE user_id = ? AND purpose = ? AND consumed_at IS NULL
            ORDER BY created_at DESC
            LIMIT 1
            "#,
        )
        .bind(user_id)
        .bind(purpose.as_str())
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| {
            AppError::Validation("no active OTP found; please request a new code".to_string())
        })?;

        let otp_id: String = row.get("id");
        let stored_hash: String = row.get("code_hash");
        let expires_str: String = row.get("expires_at");
        let expires_at = parse_ts(&expires_str)?;

        if now > expires_at {
            return Err(AppError::Validation("OTP code has expired".to_string()));
        }
        if stored_hash != code_hash {
            return Err(AppError::Validation("invalid OTP code".to_string()));
        }

        sqlx::query("UPDATE otp_codes SET consumed_at = ? WHERE id = ?")
            .bind(&now_str)
            .bind(&otp_id)
            .execute(&mut *tx)
            .await?;

        match purpose {
            OtpPurpose::EmailVerification => {
                sqlx::query(
                    "UPDATE users SET email_verified = 1, email_verified_at = COALESCE(email_verified_at, ?), updated_at = ? WHERE id = ?",
                )
                .bind(&now_str)
                .bind(&now_str)
                .bind(user_id)
                .execute(&mut *tx)
                .await?;
            }
            OtpPurpose::PhoneVerification => {
                sqlx::query(
                    "UPDATE users SET phone_verified = 1, phone_verified_at = COALESCE(phone_verified_at, ?), updated_at = ? WHERE id = ?",
                )
                .bind(&now_str)
                .bind(&now_str)
                .bind(user_id)
                .execute(&mut *tx)
                .await?;
            }
        }

        let sql = format!("SELECT {USER_COLUMNS} FROM users WHERE id = ?");
        let user_row = sqlx::query(&sql).bind(user_id).fetch_one(&mut *tx).await?;

        tx.commit().await?;
        parse_user_row(user_row)
    }

    pub async fn mark_last_login(&self, user_id: &str) -> AppResult<User> {
        let now_str = Utc::now().to_rfc3339();
        sqlx::query("UPDATE users SET last_login_at = ?, updated_at = ? WHERE id = ?")
            .bind(&now_str)
            .bind(&now_str)
            .bind(user_id)
            .execute(&self.pool)
            .await?;

        self.find_by_id(user_id)
            .await?
            .ok_or_else(|| AppError::NotFound("user not found".to_string()))
    }

    pub async fn save_kyc_profile(
        &self,
        user_id: &str,
        bvn_hash: &str,
        details: &BvnDetails,
    ) -> AppResult<KycProfile> {
        let now = Utc::now();
        let now_str = now.to_rfc3339();
        let kyc_id = new_id();

        let mut tx = self.pool.begin().await?;

        let existing_bvn: Option<(String,)> =
            sqlx::query_as("SELECT user_id FROM kyc_profiles WHERE bvn_hash = ?")
                .bind(bvn_hash)
                .fetch_optional(&mut *tx)
                .await?;
        if let Some((owner_id,)) = existing_bvn {
            if owner_id != user_id {
                return Err(AppError::Conflict(
                    "this BVN is already linked to another account".to_string(),
                ));
            }
        }

        sqlx::query(
            r#"
            INSERT INTO kyc_profiles
                (id, user_id, bvn_hash, bvn_last4, first_name, last_name, middle_name, date_of_birth, phone_number, gender, provider_reference, verified_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(user_id) DO UPDATE SET
                bvn_hash = excluded.bvn_hash,
                bvn_last4 = excluded.bvn_last4,
                first_name = excluded.first_name,
                last_name = excluded.last_name,
                middle_name = excluded.middle_name,
                date_of_birth = excluded.date_of_birth,
                phone_number = excluded.phone_number,
                gender = excluded.gender,
                provider_reference = excluded.provider_reference,
                verified_at = excluded.verified_at
            "#,
        )
        .bind(&kyc_id)
        .bind(user_id)
        .bind(bvn_hash)
        .bind(&details.bvn_last4)
        .bind(&details.first_name)
        .bind(&details.last_name)
        .bind(&details.middle_name)
        .bind(&details.date_of_birth)
        .bind(&details.phone_number)
        .bind(&details.gender)
        .bind(&details.provider_reference)
        .bind(&now_str)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            r#"
            UPDATE users SET
                first_name = ?,
                last_name = ?,
                middle_name = ?,
                date_of_birth = ?,
                gender = ?,
                kyc_verified = 1,
                updated_at = ?
            WHERE id = ?
            "#,
        )
        .bind(&details.first_name)
        .bind(&details.last_name)
        .bind(&details.middle_name)
        .bind(&details.date_of_birth)
        .bind(&details.gender)
        .bind(&now_str)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;

        let stored_id: String = sqlx::query_scalar("SELECT id FROM kyc_profiles WHERE user_id = ?")
            .bind(user_id)
            .fetch_one(&mut *tx)
            .await?;

        tx.commit().await?;

        Ok(KycProfile {
            id: stored_id,
            user_id: user_id.to_string(),
            bvn_last4: details.bvn_last4.clone(),
            first_name: details.first_name.clone(),
            last_name: details.last_name.clone(),
            middle_name: details.middle_name.clone(),
            date_of_birth: details.date_of_birth.clone(),
            phone_number: details.phone_number.clone(),
            gender: details.gender.clone(),
            provider_reference: details.provider_reference.clone(),
            verified_at: now,
        })
    }

    pub async fn get_kyc_profile(&self, user_id: &str) -> AppResult<Option<KycProfile>> {
        let row = sqlx::query(
            r#"
            SELECT id, user_id, bvn_last4, first_name, last_name, middle_name, date_of_birth, phone_number, gender, provider_reference, verified_at
            FROM kyc_profiles
            WHERE user_id = ?
            "#,
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?;

        row.map(|r| {
            let verified_at: String = r.get("verified_at");
            Ok(KycProfile {
                id: r.get("id"),
                user_id: r.get("user_id"),
                bvn_last4: r.get("bvn_last4"),
                first_name: r.get("first_name"),
                last_name: r.get("last_name"),
                middle_name: r.get("middle_name"),
                date_of_birth: r.get("date_of_birth"),
                phone_number: r.get("phone_number"),
                gender: r.get("gender"),
                provider_reference: r.get("provider_reference"),
                verified_at: parse_ts(&verified_at)?,
            })
        })
        .transpose()
    }
}

fn parse_user_row(row: sqlx::sqlite::SqliteRow) -> AppResult<User> {
    let created_at: String = row.get("created_at");
    let updated_at: String = row.get("updated_at");
    Ok(User {
        id: row.get("id"),
        email: row.get("email"),
        phone: row.get("phone"),
        first_name: row.get("first_name"),
        last_name: row.get("last_name"),
        middle_name: row.get("middle_name"),
        date_of_birth: row.get("date_of_birth"),
        gender: row.get("gender"),
        status: row.get("status"),
        email_verified: row.get::<i64, _>("email_verified") != 0,
        phone_verified: row.get::<i64, _>("phone_verified") != 0,
        kyc_verified: row.get::<i64, _>("kyc_verified") != 0,
        last_login_at: parse_opt_ts(row.get("last_login_at"))?,
        email_verified_at: parse_opt_ts(row.get("email_verified_at"))?,
        phone_verified_at: parse_opt_ts(row.get("phone_verified_at"))?,
        created_at: parse_ts(&created_at)?,
        updated_at: parse_ts(&updated_at)?,
    })
}

fn parse_opt_ts(value: Option<String>) -> AppResult<Option<DateTime<Utc>>> {
    match value {
        Some(v) if !v.is_empty() => Ok(Some(parse_ts(&v)?)),
        _ => Ok(None),
    }
}

pub(crate) fn parse_ts(value: &str) -> AppResult<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|e| AppError::Internal(format!("invalid timestamp in DB: {e}")))
}
