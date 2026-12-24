# Crypto-to-NGN Backend (Rust)

A scalable, best-practices Rust backend for **instant crypto-to-NGN conversion (zero crypto custody)** and **NGN bank payouts**, built with **Axum**, **Tokio**, **SQLx**, and a **double-entry NGN ledger**.

Every external dependency (Email OTP, SMS OTP, BVN KYC, Crypto Off-Ramp, NGN Bank Payouts) is abstracted behind an async Rust trait in `src/providers/traits.rs`, with realistic deterministic mock implementations in `src/providers/mocks.rs`.

---

## Core Guarantees

- **Zero Crypto Custody**: Incoming crypto deposits (BTC, ETH, USDT-TRC20, USDT-ERC20, USDC-SOL, SOL) are converted straight into NGN on arrival and credited to the user's NGN ledger account. The system never stores crypto balances.
- **Double-Entry NGN Accounting**: All NGN amounts are stored as integer **kobo** (`i64`, 1 NGN = 100 kobo) — never floats. Every credit, debit, and failure reversal writes balanced debit/credit rows in `ledger_entries` against system clearing accounts (`sys:crypto_offramp_clearing`, `sys:bank_payout_clearing`).
- **Idempotency & Concurrency Safety**:
  - Crypto deposit webhooks are idempotent on `provider_event_id`.
  - Bank payouts are idempotent on `Idempotency-Key` (header or body).
  - Balance debits use an atomic SQL guard (`WHERE id = ? AND balance_kobo >= ?`) inside a DB transaction to prevent race conditions and overdrafts.
  - Failed bank payouts automatically post a double-entry reversal back to the user's NGN account.
- **KYC Gating**: Users must verify both email and phone OTPs to receive a JWT, and verify their 11-digit BVN before generating deposit addresses or initiating bank payouts. Raw BVNs are never stored — only a keyed SHA-256 hash and the last 4 digits.

---

## Architecture

```
src/
├── main.rs               # Entrypoint, tracing, server boot
├── lib.rs                # AppState wiring & router export
├── config.rs             # Environment configuration
├── error.rs              # Structured JSON error responses { "error": { "code", "message" } }
├── domain/               # Money (Kobo), User/KYC, Ledger, Crypto, Payout domain types
├── providers/
│   ├── traits.rs         # Async provider traits (Email, SMS, BVN, CryptoOffRamp, BankPayout)
│   ├── mocks.rs          # Deterministic mocks + HMAC-SHA256 webhook verification
│   └── mod.rs            # ProviderRegistry dependency injection container
├── repo/                 # SQLx repositories (users, double-entry ledger, crypto, payouts)
├── services/             # Business logic (auth, kyc, dashboard, deposits, payouts)
└── api/                  # Axum router, JWT extractor, DTOs, middleware, route handlers
migrations/               # SQLite migrations (auto-applied on startup & tests)
migrations_postgres/      # Production PostgreSQL equivalent schema
tests/end_to_end.rs       # Full HTTP end-to-end integration tests
```

---

## Swapping Mock Providers for Real Providers

1. Implement the relevant trait from `src/providers/traits.rs`:
   - `EmailProvider` (e.g., Resend, Postmark, SES)
   - `SmsProvider` (e.g., Termii, Twilio)
   - `BvnProvider` (e.g., Dojah, Prembly, SmileID, Mono)
   - `CryptoOffRampProvider` (e.g., Yellow Card, Quidax, Busha, Fireblocks + OTC)
   - `BankPayoutProvider` (e.g., Paystack Transfers, Flutterwave, Monnify, NIBSS)
2. Wire your implementation into `ProviderRegistry` in `src/providers/mod.rs`.
3. Zero changes are required in `src/services/`, `src/repo/`, or `src/api/`.

---

## Running Locally & Testing

```bash
# Run formatting check, clippy lints, and full integration tests
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test

# Run the server locally (SQLite file DB)
cp .env.example .env
cargo run
```

---

## API Endpoints

### Health
- `GET /health` — Liveness probe
- `GET /ready` — Readiness probe (checks DB connectivity)

### Onboarding & Auth
- `POST /api/v1/auth/register` — Register with `{ "email", "phone" }`, sends email & SMS OTPs
- `POST /api/v1/auth/verify-email` — Verify email OTP `{ "email", "code" }`
- `POST /api/v1/auth/verify-phone` — Verify phone OTP `{ "phone", "code" }` (returns JWT once both email & phone are verified)
- `POST /api/v1/auth/resend-otp` — Resend OTP

### KYC (Bearer JWT)
- `POST /api/v1/kyc/bvn` — Submit 11-digit BVN `{ "bvn" }` and retrieve verified KYC details
- `GET /api/v1/kyc/profile` — Fetch saved KYC profile

### Dashboard (Bearer JWT)
- `GET /api/v1/dashboard` — Profile, KYC status, NGN balance (kobo + NGN), supported crypto assets, recent ledger transactions

### Crypto Deposits (Zero Custody -> Instant NGN)
- `GET /api/v1/deposits/assets` — List supported crypto assets & current NGN rates
- `GET /api/v1/deposits/quote?asset=USDT&network=TRC20&amount=100` — Quote instant NGN conversion
- `POST /api/v1/deposits/addresses` — Generate/fetch deposit address (JWT + KYC required)
- `GET /api/v1/deposits/addresses` — List user deposit addresses
- `GET /api/v1/deposits` — List converted deposits
- `POST /api/v1/webhooks/crypto-deposit` — Signed provider webhook (`X-Webhook-Signature`) for instant NGN credit
- `POST /api/v1/dev/simulate-deposit` — Dev helper to simulate an incoming crypto deposit & instant NGN credit

### NGN Bank Payouts
- `GET /api/v1/payouts/banks` — List supported Nigerian banks
- `POST /api/v1/payouts/resolve-account` — Resolve account name `{ "bank_code", "account_number" }` (JWT)
- `POST /api/v1/payouts` — Initiate NGN bank transfer (JWT + KYC + `Idempotency-Key`)
- `GET /api/v1/payouts` — List user payouts
- `GET /api/v1/payouts/{id}` — Get single payout
- `POST /api/v1/webhooks/bank-payout` — Signed provider webhook (`X-Webhook-Signature`) for settlement or automatic failure reversal

---

## Quick `curl` Walkthrough

```bash
# 1. Register (check server logs for the mocked email & SMS OTP codes)
curl -s -X POST http://localhost:8080/api/v1/auth/register \
  -H "Content-Type: application/json" \
  -d '{"email":"user@example.com","phone":"+2348012345678"}' | jq

# 2. Verify email & phone OTPs (second call returns access_token)
curl -s -X POST http://localhost:8080/api/v1/auth/verify-email \
  -H "Content-Type: application/json" \
  -d '{"email":"user@example.com","code":"<EMAIL_OTP>"}' | jq

TOKEN=$(curl -s -X POST http://localhost:8080/api/v1/auth/verify-phone \
  -H "Content-Type: application/json" \
  -d '{"phone":"+2348012345678","code":"<SMS_OTP>"}' | jq -r '.access_token')

# 3. Submit BVN
curl -s -X POST http://localhost:8080/api/v1/kyc/bvn \
  -H "Authorization: Bearer $TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"bvn":"22234567891"}' | jq

# 4. Simulate a 100 USDT deposit (instant NGN credit)
curl -s -X POST http://localhost:8080/api/v1/dev/simulate-deposit \
  -H "Authorization: Bearer $TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"asset":"USDT","network":"TRC20","crypto_amount":"100.00"}' | jq

# 5. View dashboard
curl -s http://localhost:8080/api/v1/dashboard \
  -H "Authorization: Bearer $TOKEN" | jq

# 6. Send NGN payout to GTBank
curl -s -X POST http://localhost:8080/api/v1/payouts \
  -H "Authorization: Bearer $TOKEN" \
  -H "Idempotency-Key: payout-001" \
  -H "Content-Type: application/json" \
  -d '{"bank_code":"058","account_number":"0123456789","amount_kobo":5000000,"narration":"Transfer"}' | jq
```
