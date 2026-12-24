-- Production PostgreSQL equivalent schema for Crypto-to-NGN Backend
-- Primary keys use CHAR(32) hyphenless UUID hex strings.
CREATE TABLE IF NOT EXISTS users (
    id CHAR(32) PRIMARY KEY,
    email TEXT NOT NULL UNIQUE,
    phone TEXT NOT NULL UNIQUE,
    first_name TEXT,
    last_name TEXT,
    middle_name TEXT,
    date_of_birth TEXT,
    gender TEXT,
    status TEXT NOT NULL DEFAULT 'active',
    email_verified BOOLEAN NOT NULL DEFAULT FALSE,
    phone_verified BOOLEAN NOT NULL DEFAULT FALSE,
    kyc_verified BOOLEAN NOT NULL DEFAULT FALSE,
    last_login_at TIMESTAMPTZ,
    email_verified_at TIMESTAMPTZ,
    phone_verified_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS otp_codes (
    id CHAR(32) PRIMARY KEY,
    user_id CHAR(32) NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    purpose TEXT NOT NULL CHECK (purpose IN ('email_verification', 'phone_verification')),
    target TEXT NOT NULL,
    code_hash TEXT NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    consumed_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_otp_codes_lookup ON otp_codes(user_id, purpose, consumed_at);

CREATE TABLE IF NOT EXISTS kyc_profiles (
    id CHAR(32) PRIMARY KEY,
    user_id CHAR(32) NOT NULL UNIQUE REFERENCES users(id) ON DELETE CASCADE,
    bvn_hash TEXT NOT NULL UNIQUE,
    bvn_last4 CHAR(4) NOT NULL,
    first_name TEXT NOT NULL,
    last_name TEXT NOT NULL,
    middle_name TEXT,
    date_of_birth DATE NOT NULL,
    phone_number TEXT NOT NULL,
    gender TEXT NOT NULL,
    provider_reference TEXT NOT NULL,
    verified_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS ledger_accounts (
    id TEXT PRIMARY KEY,
    user_id CHAR(32) REFERENCES users(id) ON DELETE RESTRICT,
    account_type TEXT NOT NULL CHECK (account_type IN ('user_ngn', 'system_clearing')),
    currency CHAR(3) NOT NULL DEFAULT 'NGN',
    balance_kobo BIGINT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_ledger_accounts_user_ngn
    ON ledger_accounts(user_id, currency)
    WHERE user_id IS NOT NULL;

CREATE TABLE IF NOT EXISTS ledger_transactions (
    id CHAR(32) PRIMARY KEY,
    idempotency_key TEXT NOT NULL UNIQUE,
    tx_type TEXT NOT NULL CHECK (tx_type IN ('crypto_deposit_credit', 'bank_payout_debit', 'bank_payout_reversal')),
    reference TEXT NOT NULL,
    description TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS ledger_entries (
    id CHAR(32) PRIMARY KEY,
    transaction_id CHAR(32) NOT NULL REFERENCES ledger_transactions(id) ON DELETE RESTRICT,
    account_id TEXT NOT NULL REFERENCES ledger_accounts(id) ON DELETE RESTRICT,
    direction TEXT NOT NULL CHECK (direction IN ('debit', 'credit')),
    amount_kobo BIGINT NOT NULL CHECK (amount_kobo > 0),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_ledger_entries_account ON ledger_entries(account_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_ledger_entries_tx ON ledger_entries(transaction_id);

CREATE TABLE IF NOT EXISTS crypto_deposit_addresses (
    id CHAR(32) PRIMARY KEY,
    user_id CHAR(32) NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    asset TEXT NOT NULL,
    network TEXT NOT NULL,
    address TEXT NOT NULL UNIQUE,
    memo TEXT,
    provider_reference TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (user_id, asset, network)
);

CREATE TABLE IF NOT EXISTS crypto_deposits (
    id CHAR(32) PRIMARY KEY,
    user_id CHAR(32) NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    deposit_address_id CHAR(32) NOT NULL REFERENCES crypto_deposit_addresses(id) ON DELETE RESTRICT,
    provider_event_id TEXT NOT NULL UNIQUE,
    asset TEXT NOT NULL,
    network TEXT NOT NULL,
    crypto_amount TEXT NOT NULL,
    tx_hash TEXT NOT NULL,
    rate_ngn_per_unit TEXT NOT NULL,
    ngn_amount_kobo BIGINT NOT NULL CHECK (ngn_amount_kobo > 0),
    ledger_transaction_id CHAR(32) NOT NULL REFERENCES ledger_transactions(id) ON DELETE RESTRICT,
    status TEXT NOT NULL CHECK (status IN ('converted_and_credited')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_crypto_deposits_user ON crypto_deposits(user_id, created_at DESC);

CREATE TABLE IF NOT EXISTS bank_payouts (
    id CHAR(32) PRIMARY KEY,
    user_id CHAR(32) NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    idempotency_key TEXT NOT NULL UNIQUE,
    bank_code TEXT NOT NULL,
    bank_name TEXT NOT NULL,
    account_number TEXT NOT NULL,
    account_name TEXT NOT NULL,
    amount_kobo BIGINT NOT NULL CHECK (amount_kobo > 0),
    narration TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('pending', 'processing', 'settled', 'failed_reversed')),
    provider_reference TEXT,
    failure_reason TEXT,
    debit_ledger_tx_id CHAR(32) NOT NULL REFERENCES ledger_transactions(id) ON DELETE RESTRICT,
    reversal_ledger_tx_id CHAR(32) REFERENCES ledger_transactions(id) ON DELETE RESTRICT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_bank_payouts_user ON bank_payouts(user_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_bank_payouts_provider_ref ON bank_payouts(provider_reference);
