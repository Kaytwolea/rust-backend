# Crypto-to-NGN Backend API

HTTP API for instant crypto-to-NGN conversion (zero crypto custody) and NGN bank payouts.

- Base URL (local): `http://localhost:8080`
- JSON request bodies use `Content-Type: application/json`
- Every HTTP response uses the envelope `{ status, message, data }`
- Every response includes an `x-request-id` header
- CORS is permissive (`Access-Control-Allow-Origin: *`)
- Primary IDs are 32-character lowercase hex UUID v7 values with no hyphens
- OTP codes are encrypted with AES-256-GCM and stored in the cache with a TTL, not in the database
- Machine-readable contract: [`docs/openapi.yaml`](openapi.yaml)

Import `docs/openapi.yaml` into Postman, Insomnia, or Swagger UI.

---

## Authentication and headers

| Header | Used by | Description |
| --- | --- | --- |
| `Authorization: Bearer <token>` | Protected user routes | JWT issued after both email and phone OTPs are verified. `bearer` is also accepted. |
| `Idempotency-Key` | `POST /api/v1/payouts` | Unique key for a payout. May also be sent as JSON field `idempotency_key`. The header wins if both are present. |
| `X-Webhook-Signature` | Provider webhooks | Lowercase hex HMAC-SHA256 of the **raw request body**. Crypto deposits use `CRYPTO_WEBHOOK_SECRET`. Bank payouts use `PAYOUT_WEBHOOK_SECRET`. |
| `Content-Type: application/json` | JSON POST bodies | Required for JSON endpoints. |

JWT claims: `sub` (user id), `email`, `iat`, `exp`. Default lifetime is `JWT_TTL_SECONDS` (86400).

### Webhook signature

```text
X-Webhook-Signature = hex(HMAC_SHA256(secret, raw_body_bytes))
```

The signature is computed over the exact bytes posted. Re-serializing JSON can change whitespace and invalidate the signature.

Example (local default crypto secret):

```bash
BODY='{"provider_event_id":"evt_usdt_001","deposit_address":"TDE0F015945491A00EDCDDF56E880F7AA8","asset":"USDT","network":"TRC20","crypto_amount":"100.00","tx_hash":"0xabc123def456","rate_ngn_per_unit":"1580.00","ngn_amount_kobo":15800000}'
SIG=$(printf '%s' "$BODY" | openssl dgst -sha256 -hmac 'dev-crypto-webhook-secret' | awk '{print $2}')
curl -s -X POST http://localhost:8080/api/v1/webhooks/crypto-deposit \
  -H "Content-Type: application/json" \
  -H "X-Webhook-Signature: $SIG" \
  -d "$BODY"
```

---

## Response envelope

Every endpoint, including `/health`, `/ready`, auth, KYC, dashboard, deposits, payouts, and webhooks, returns exactly these three fields:

```json
{
  "status": true,
  "message": "Service is healthy",
  "data": {
    "status": "ok",
    "service": "crypto-ngn-backend"
  }
}
```

| Field | Success (2xx) | Error |
| --- | --- | --- |
| `status` | `true` | `false` |
| `message` | Success summary | Exact error or validation error message |
| `data` | Payload object | `null` |

### Field validation errors

Invalid or missing JSON fields, query parameters, email, phone, 11-digit BVN, positive `amount_kobo`, `bank_code`, and 10-digit `account_number` return HTTP `422`. `message` is the exact validation error:

```json
{
  "status": false,
  "message": "invalid email address",
  "data": null
}
```

A missing JSON field uses the same envelope, for example `"missing field \`phone\`"`. When more than one field fails, `message` joins the field errors, for example `"email: invalid email address; phone: invalid phone number (expected 10-16 characters, e.g. +2348012345678)"`.

### Domain errors

Domain errors keep their original HTTP status. `message` is the exact error text:

```json
{
  "status": false,
  "message": "complete BVN verification before generating crypto deposit addresses",
  "data": null
}
```

| HTTP | Typical `message` |
| --- | --- |
| 400 | Bad OTP, unsupported asset, missing idempotency key, unknown bank, invalid webhook payload |
| 401 | Missing/invalid JWT, missing/invalid webhook signature |
| 403 | Phone/email not verified, accessing another user's payout, KYC required, dev endpoints disabled |
| 404 | Unknown user, KYC profile, payout, BVN, bank account, or deposit address |
| 409 | Duplicate email/phone, BVN already linked, illegal payout status transition |
| 422 | Field-level or JSON/query extraction failure, or insufficient NGN balance |
| 502 | External provider failure (message is prefixed with `external provider error:`) |
| 500 | Database failure (`an internal database error occurred`) or unexpected server failure (`an internal error occurred`) |

---

## Money and timestamps

- Ledger amounts are integer **kobo** (`1 NGN = 100 kobo`). Never send floats for `amount_kobo`.
- Display fields such as `ngn_balance`, `amount_ngn`, and `estimated_ngn` are decimal strings with two places (`"158000.00"`).
- Crypto amounts and rates are decimal strings.
- Timestamps are UTC RFC 3339, for example `"2026-12-24T21:29:28.318194647Z"`.

---

## Endpoint index

| Method | Path | Auth |
| --- | --- | --- |
| `GET` | `/health` | None |
| `GET` | `/ready` | None |
| `POST` | `/api/v1/auth/register` | None |
| `POST` | `/api/v1/auth/verify-email` | None |
| `POST` | `/api/v1/auth/verify-phone` | None |
| `POST` | `/api/v1/auth/resend-otp` | None |
| `POST` | `/api/v1/kyc/bvn` | Bearer JWT |
| `GET` | `/api/v1/kyc/profile` | Bearer JWT |
| `GET` | `/api/v1/dashboard` | Bearer JWT |
| `GET` | `/api/v1/deposits/assets` | None |
| `GET` | `/api/v1/deposits/quote` | None |
| `POST` | `/api/v1/deposits/addresses` | Bearer JWT + KYC |
| `GET` | `/api/v1/deposits/addresses` | Bearer JWT |
| `GET` | `/api/v1/deposits` | Bearer JWT |
| `POST` | `/api/v1/webhooks/crypto-deposit` | `X-Webhook-Signature` |
| `POST` | `/api/v1/dev/simulate-deposit` | Bearer JWT + KYC (dev only) |
| `GET` | `/api/v1/payouts/banks` | None |
| `POST` | `/api/v1/payouts/resolve-account` | Bearer JWT |
| `POST` | `/api/v1/payouts` | Bearer JWT + KYC + `Idempotency-Key` |
| `GET` | `/api/v1/payouts` | Bearer JWT |
| `GET` | `/api/v1/payouts/{id}` | Bearer JWT |
| `POST` | `/api/v1/webhooks/bank-payout` | `X-Webhook-Signature` |

---

## Health

### `GET /health`

Liveness probe. Does not check the database.

**Response `200`**

```json
{
  "status": true,
  "message": "Service is healthy",
  "data": {
    "status": "ok",
    "service": "crypto-ngn-backend"
  }
}
```

### `GET /ready`

Readiness probe. Runs `SELECT 1` against the database.

**Response `200`**

```json
{
  "status": true,
  "message": "Service is ready",
  "data": {
    "status": "ready",
    "service": "crypto-ngn-backend"
  }
}
```

**Errors:** `500` if the database is unreachable.

---

## Auth and onboarding

Mock email/SMS providers log OTP codes to the server console:

```text
[MOCK EMAIL] Sent verification OTP to_email=user@example.com otp_code=238473
[MOCK SMS] Sent verification OTP to_phone=+2348012345678 otp_code=697323
```

A JWT is returned only after **both** email and phone are verified.

OTP codes, attempt counts, and expiry metadata are encrypted before they are written to the cache. The default TTL is 10 minutes (`OTP_TTL_SECONDS=600`). A successful verification deletes the cached OTP immediately. After `OTP_MAX_ATTEMPTS` failed tries, the cached OTP is deleted and a new code must be requested.

### `POST /api/v1/auth/register`

Creates a user, a zero-balance NGN ledger account, and sends email + SMS OTPs.

**Request**

```json
{
  "email": "user@example.com",
  "phone": "+2348012345678"
}
```

Email is trimmed and lowercased. Phone keeps digits and a leading `+`; length must be 10–16 characters.

**Response `201`**

```json
{
  "status": true,
  "message": "Verification OTPs sent to email and phone number",
  "data": {
    "user": {
      "id": "2e3446939e034af6bc3a6f66935ae147",
      "email": "user@example.com",
      "phone": "+2348012345678",
      "first_name": null,
      "last_name": null,
      "middle_name": null,
      "date_of_birth": null,
      "gender": null,
      "status": "active",
      "email_verified": false,
      "phone_verified": false,
      "kyc_verified": false,
      "last_login_at": null,
      "email_verified_at": null,
      "phone_verified_at": null,
      "created_at": "2026-12-24T21:29:28.318194647Z",
      "updated_at": "2026-12-24T21:29:28.318194647Z"
    },
    "message": "Verification OTPs sent to email and phone number"
  }
}
```

**Errors**

- `422` — field errors such as `"invalid email address"` or `"invalid phone number (expected 10-16 characters, e.g. +2348012345678)"`
- `409` — `"a user with that email or phone number already exists"`

### `POST /api/v1/auth/verify-email`

**Request**

```json
{
  "email": "user@example.com",
  "code": "238473"
}
```

**Response `200`** (phone still unverified, so `access_token` is `null`)

```json
{
  "status": true,
  "message": "Email verified",
  "data": {
    "user": {
      "id": "2e3446939e034af6bc3a6f66935ae147",
      "email": "user@example.com",
      "phone": "+2348012345678",
      "first_name": null,
      "last_name": null,
      "middle_name": null,
      "date_of_birth": null,
      "gender": null,
      "status": "active",
      "email_verified": true,
      "phone_verified": false,
      "kyc_verified": false,
      "last_login_at": null,
      "email_verified_at": "2026-12-24T21:29:34.510931242Z",
      "phone_verified_at": null,
      "created_at": "2026-12-24T21:29:28.318194647Z",
      "updated_at": "2026-12-24T21:29:34.510931242Z"
    },
    "access_token": null
  }
}
```

**Errors**

- `400` — `"invalid OTP code"`, `"OTP code has expired"`, `"no active OTP found; please request a new code"`, `"too many invalid OTP attempts; please request a new code"`
- `404` — `"user not found"`

### `POST /api/v1/auth/verify-phone`

**Request**

```json
{
  "phone": "+2348012345678",
  "code": "697323"
}
```

**Response `200`** (both channels verified)

```json
{
  "status": true,
  "message": "Phone verified",
  "data": {
    "user": {
      "id": "2e3446939e034af6bc3a6f66935ae147",
      "email": "user@example.com",
      "phone": "+2348012345678",
      "first_name": null,
      "last_name": null,
      "middle_name": null,
      "date_of_birth": null,
      "gender": null,
      "status": "active",
      "email_verified": true,
      "phone_verified": true,
      "kyc_verified": false,
      "last_login_at": "2026-12-24T21:29:34.548705720Z",
      "email_verified_at": "2026-12-24T21:29:34.510931242Z",
      "phone_verified_at": "2026-12-24T21:29:34.548705720Z",
      "created_at": "2026-12-24T21:29:28.318194647Z",
      "updated_at": "2026-12-24T21:29:34.548705720Z"
    },
    "access_token": "eyJ0eXAiOiJKV1QiLCJhbGciOiJIUzI1NiJ9.example.signature"
  }
}
```

Use `access_token` as `Authorization: Bearer <token>` on later calls.

**Errors:** same OTP / not-found errors as email verification.

### `POST /api/v1/auth/resend-otp`

**Request** (email)

```json
{
  "email": "user@example.com",
  "purpose": "email_verification"
}
```

**Request** (phone)

```json
{
  "phone": "+2348012345678",
  "purpose": "phone_verification"
}
```

`purpose` is `email_verification` or `phone_verification`.

**Response `200`**

```json
{
  "status": true,
  "message": "OTP resent successfully",
  "data": {
    "message": "OTP resent successfully"
  }
}
```

**Errors**

- `422` — `"email is required for email_verification"` or `"phone is required for phone_verification"`
- `404` — `"user not found"`

---

## KYC

Protected routes require `Authorization: Bearer <token>`.

Common auth errors:

- `401` — `"missing Authorization header"`
- `401` — `"Authorization header must use Bearer scheme"`
- `401` — `"invalid or expired access token"`

### `POST /api/v1/kyc/bvn`

Looks up an 11-digit BVN and stores a keyed hash plus last 4 digits. Raw BVN is not stored. On success, the user's `first_name`, `last_name`, `middle_name`, `date_of_birth`, and `gender` are copied onto the user record. Email and phone must already be verified.

**Headers:** `Authorization: Bearer <token>`

**Request**

```json
{
  "bvn": "22234567891"
}
```

Mock provider: any valid 11-digit BVN except `00000000000` succeeds. Persona is deterministic from the BVN.

**Response `200`**

```json
{
  "status": true,
  "message": "BVN verified",
  "data": {
    "verified": true,
    "full_name": "Ibrahim Musa Suleiman",
    "profile": {
      "id": "c1a2b3c4d5e6f708192a3b4c5d6e7f80",
      "user_id": "2e3446939e034af6bc3a6f66935ae147",
      "bvn_last4": "7891",
      "first_name": "Ibrahim",
      "last_name": "Suleiman",
      "middle_name": "Musa",
      "date_of_birth": "1991-02-22",
      "phone_number": "+2348035557891",
      "gender": "Male",
      "provider_reference": "mock_bvn_9e6b8ea4fa08",
      "verified_at": "2026-12-24T21:29:34.741997612Z"
    }
  }
}
```

**Errors**

- `422` — `"BVN must be exactly 11 numeric digits"`
- `403` — `"email and phone must be verified before submitting BVN"`
- `404` — `"BVN record not found at identity provider"` (mock BVN `00000000000`)
- `409` — `"this BVN is already linked to another account"`

### `GET /api/v1/kyc/profile`

**Headers:** `Authorization: Bearer <token>`

**Response `200`:** same shape as BVN submission.

**Errors:** `404` — `"KYC profile not found; submit BVN first"`

---

## Dashboard

### `GET /api/v1/dashboard`

**Headers:** `Authorization: Bearer <token>`

**Response `200`**

```json
{
  "status": true,
  "message": "Dashboard retrieved",
  "data": {
    "user": {
      "id": "2e3446939e034af6bc3a6f66935ae147",
      "email": "user@example.com",
      "phone": "+2348012345678",
      "first_name": "Ibrahim",
      "last_name": "Suleiman",
      "middle_name": "Musa",
      "date_of_birth": "1991-02-22",
      "gender": "Male",
      "status": "active",
      "email_verified": true,
      "phone_verified": true,
      "kyc_verified": true,
      "last_login_at": "2026-12-24T21:29:34.548705720Z",
      "email_verified_at": "2026-12-24T21:29:34.510931242Z",
      "phone_verified_at": "2026-12-24T21:29:34.548705720Z",
      "created_at": "2026-12-24T21:29:28.318194647Z",
      "updated_at": "2026-12-24T21:29:34.741997612Z"
    },
    "kyc_profile": {
      "id": "c1a2b3c4d5e6f708192a3b4c5d6e7f80",
      "user_id": "2e3446939e034af6bc3a6f66935ae147",
      "bvn_last4": "7891",
      "first_name": "Ibrahim",
      "last_name": "Suleiman",
      "middle_name": "Musa",
      "date_of_birth": "1991-02-22",
      "phone_number": "+2348035557891",
      "gender": "Male",
      "provider_reference": "mock_bvn_9e6b8ea4fa08",
      "verified_at": "2026-12-24T21:29:34.741997612Z"
    },
    "ngn_balance_kobo": 0,
    "ngn_balance": "0.00",
    "crypto_custody_policy": "zero_custody_instant_ngn_conversion",
    "supported_crypto_assets": [
      {
        "asset": "USDT",
        "network": "TRC20",
        "display_name": "Tether (TRON / TRC-20)",
        "min_deposit": "5.00",
        "rate_ngn_per_unit": "1580.00"
      }
    ],
    "recent_transactions": []
  }
}
```

`kyc_profile` is `null` until BVN KYC succeeds. `recent_transactions` returns up to 20 user ledger entries. After activity, an entry looks like:

```json
{
  "entry_id": "09ca5374275f4e499cda1ace796cce6d",
  "transaction_id": "71351abfb35a4369ac7f343ee06f2b16",
  "tx_type": "crypto_deposit_credit",
  "direction": "credit",
  "amount_kobo": 15800000,
  "amount_ngn": "158000.00",
  "reference": "0xabc123def456",
  "description": "Instant conversion of 100.00 USDT (TRC20) to NGN at 1580.00 NGN/USDT",
  "created_at": "2026-12-24T21:29:43.442899341Z"
}
```

`tx_type` is `crypto_deposit_credit`, `bank_payout_debit`, or `bank_payout_reversal`. `direction` is `debit` or `credit`.

---

## Crypto deposits

Incoming crypto is converted to NGN immediately. The API never returns a crypto wallet balance.

Supported mock pairs: `USDT/TRC20`, `USDT/ERC20`, `USDC/SOL`, `BTC/BITCOIN`, `ETH/ERC20`, `SOL/SOL`.

### `GET /api/v1/deposits/assets`

**Response `200`**

```json
{
  "status": true,
  "message": "Supported crypto assets retrieved",
  "data": {
    "assets": [
      {
        "asset": "USDT",
        "network": "TRC20",
        "display_name": "Tether (TRON / TRC-20)",
        "min_deposit": "5.00",
        "rate_ngn_per_unit": "1580.00"
      },
      {
        "asset": "USDT",
        "network": "ERC20",
        "display_name": "Tether (Ethereum / ERC-20)",
        "min_deposit": "10.00",
        "rate_ngn_per_unit": "1580.00"
      },
      {
        "asset": "USDC",
        "network": "SOL",
        "display_name": "USD Coin (Solana)",
        "min_deposit": "5.00",
        "rate_ngn_per_unit": "1578.00"
      },
      {
        "asset": "BTC",
        "network": "BITCOIN",
        "display_name": "Bitcoin (BTC)",
        "min_deposit": "0.0002",
        "rate_ngn_per_unit": "145000000.00"
      },
      {
        "asset": "ETH",
        "network": "ERC20",
        "display_name": "Ethereum (ETH)",
        "min_deposit": "0.005",
        "rate_ngn_per_unit": "5200000.00"
      },
      {
        "asset": "SOL",
        "network": "SOL",
        "display_name": "Solana (SOL)",
        "min_deposit": "0.05",
        "rate_ngn_per_unit": "310000.00"
      }
    ]
  }
}
```

### `GET /api/v1/deposits/quote`

Query parameters: `asset`, `network`, `amount` (all required).

Example: `/api/v1/deposits/quote?asset=USDT&network=TRC20&amount=100.00`

**Response `200`**

```json
{
  "status": true,
  "message": "Conversion quote generated",
  "data": {
    "asset": "USDT",
    "network": "TRC20",
    "crypto_amount": "100.00",
    "rate_ngn_per_unit": "1580.00",
    "estimated_ngn_kobo": 15800000,
    "estimated_ngn": "158000.00",
    "expires_at": "2026-12-24T21:31:28.542549636Z"
  }
}
```

Quotes expire after 120 seconds in the mock provider.

**Errors**

- `400` — `"unsupported crypto asset/network pair: DOGE on DOGE"`
- `400` — `"crypto_amount must be a positive decimal"` and related amount-format messages

### `POST /api/v1/deposits/addresses`

Requires KYC. Returns the existing address for the same user/asset/network if one already exists. The handler still responds with `201`.

**Headers:** `Authorization: Bearer <token>`

**Request**

```json
{
  "asset": "USDT",
  "network": "TRC20"
}
```

**Response `201`**

```json
{
  "status": true,
  "message": "Deposit address ready",
  "data": {
    "id": "ae1675161a1848d7a2c41266c0f4aa00",
    "user_id": "2e3446939e034af6bc3a6f66935ae147",
    "asset": "USDT",
    "network": "TRC20",
    "address": "TDE0F015945491A00EDCDDF56E880F7AA8",
    "memo": null,
    "provider_reference": "mock_addr_de0f01594549",
    "created_at": "2026-12-24T21:29:34.847189063Z"
  }
}
```

**Errors**

- `403` — `"complete BVN verification before generating crypto deposit addresses"`
- `400` — unsupported asset/network pair

### `GET /api/v1/deposits/addresses`

**Headers:** `Authorization: Bearer <token>`

**Response `200`**

```json
{
  "status": true,
  "message": "Deposit addresses retrieved",
  "data": {
    "addresses": [
      {
        "id": "ae1675161a1848d7a2c41266c0f4aa00",
        "user_id": "2e3446939e034af6bc3a6f66935ae147",
        "asset": "USDT",
        "network": "TRC20",
        "address": "TDE0F015945491A00EDCDDF56E880F7AA8",
        "memo": null,
        "provider_reference": "mock_addr_de0f01594549",
        "created_at": "2026-12-24T21:29:34.847189063Z"
      }
    ]
  }
}
```

### `GET /api/v1/deposits`

Returns up to 50 converted deposits, newest first.

**Headers:** `Authorization: Bearer <token>`

**Response `200`**

```json
{
  "status": true,
  "message": "Deposits retrieved",
  "data": {
    "deposits": [
      {
        "id": "d23dacd5e47f41b78b5fa60e2fa5de00",
        "user_id": "2e3446939e034af6bc3a6f66935ae147",
        "deposit_address_id": "ae1675161a1848d7a2c41266c0f4aa00",
        "provider_event_id": "evt_usdt_001",
        "asset": "USDT",
        "network": "TRC20",
        "crypto_amount": "100.00",
        "tx_hash": "0xabc123def456",
        "rate_ngn_per_unit": "1580.00",
        "ngn_amount_kobo": 15800000,
        "ngn_amount": "158000.00",
        "ledger_transaction_id": "71351abfb35a4369ac7f343ee06f2b16",
        "status": "converted_and_credited",
        "created_at": "2026-12-24T21:29:43.443407301Z"
      }
    ]
  }
}
```

### `POST /api/v1/webhooks/crypto-deposit`

Provider callback. Verifies `X-Webhook-Signature` with `CRYPTO_WEBHOOK_SECRET`, then credits NGN. Idempotent on `provider_event_id`.

**Headers:** `X-Webhook-Signature: <hex hmac>`

**Request**

```json
{
  "provider_event_id": "evt_usdt_001",
  "deposit_address": "TDE0F015945491A00EDCDDF56E880F7AA8",
  "asset": "USDT",
  "network": "TRC20",
  "crypto_amount": "100.00",
  "tx_hash": "0xabc123def456",
  "rate_ngn_per_unit": "1580.00",
  "ngn_amount_kobo": 15800000
}
```

**Response `200`** (first delivery)

```json
{
  "status": true,
  "message": "Crypto deposit converted and credited",
  "data": {
    "deposit": {
      "id": "d23dacd5e47f41b78b5fa60e2fa5de00",
      "user_id": "2e3446939e034af6bc3a6f66935ae147",
      "deposit_address_id": "ae1675161a1848d7a2c41266c0f4aa00",
      "provider_event_id": "evt_usdt_001",
      "asset": "USDT",
      "network": "TRC20",
      "crypto_amount": "100.00",
      "tx_hash": "0xabc123def456",
      "rate_ngn_per_unit": "1580.00",
      "ngn_amount_kobo": 15800000,
      "ngn_amount": "158000.00",
      "ledger_transaction_id": "71351abfb35a4369ac7f343ee06f2b16",
      "status": "converted_and_credited",
      "created_at": "2026-12-24T21:29:43.443407301Z"
    },
    "idempotent_replay": false
  }
}
```

A replay of the same `provider_event_id` returns the same deposit with `"idempotent_replay": true` and does not credit again.

**Errors**

- `401` — `"missing x-webhook-signature header"`
- `401` — `"invalid webhook signature"` or `"invalid webhook signature encoding"`
- `400` — `"invalid crypto webhook payload: ..."` or asset/network mismatch
- `404` — `"unknown deposit address: ..."`

### `POST /api/v1/dev/simulate-deposit`

Development helper. Creates a deposit address if needed and credits NGN immediately. Disabled when `ALLOW_DEV_ENDPOINTS` is not `true`/`1`.

**Headers:** `Authorization: Bearer <token>`

**Request**

```json
{
  "asset": "BTC",
  "network": "BITCOIN",
  "crypto_amount": "0.01",
  "provider_event_id": "sim_evt_btc_001"
}
```

`provider_event_id` is optional. If omitted, the server generates `sim_evt_<uuid>`.

**Response `200`**

```json
{
  "status": true,
  "message": "Simulated crypto deposit converted and credited",
  "data": {
    "deposit": {
      "id": "797577f6886a4ee2abe25cbb55c29ccd",
      "user_id": "2e3446939e034af6bc3a6f66935ae147",
      "deposit_address_id": "0620932a55b9486ab750bc62900f14f1",
      "provider_event_id": "sim_evt_btc_001",
      "asset": "BTC",
      "network": "BITCOIN",
      "crypto_amount": "0.01",
      "tx_hash": "0xsim5c9a9ba34fbc4e95bf39dae211fe4c39",
      "rate_ngn_per_unit": "145000000.00",
      "ngn_amount_kobo": 145000000,
      "ngn_amount": "1450000.00",
      "ledger_transaction_id": "9e3767ac153d471c9ab68cebbb7115e9",
      "status": "converted_and_credited",
      "created_at": "2026-12-24T21:29:43.529855984Z"
    },
    "idempotent_replay": false
  }
}
```

**Errors**

- `403` — `"dev simulation endpoints are disabled"`
- `403` — same KYC gate as address generation

---

## NGN bank payouts

Mock banks:

| `code` | `name` |
| --- | --- |
| `058` | Guaranty Trust Bank (GTBank) |
| `044` | Access Bank |
| `057` | Zenith Bank |
| `011` | First Bank of Nigeria |
| `033` | United Bank for Africa (UBA) |
| `50211` | Kuda Microfinance Bank |
| `999992` | OPay Digital Services |
| `50515` | Moniepoint Microfinance Bank |

Payout status values: `pending`, `processing`, `settled`, `failed_reversed`. A successful initiate currently returns `processing`. Settlement or failure is confirmed by the bank-payout webhook.

### `GET /api/v1/payouts/banks`

**Response `200`**

```json
{
  "status": true,
  "message": "Banks retrieved",
  "data": {
    "banks": [
      {
        "code": "058",
        "name": "Guaranty Trust Bank (GTBank)"
      },
      {
        "code": "044",
        "name": "Access Bank"
      },
      {
        "code": "057",
        "name": "Zenith Bank"
      },
      {
        "code": "011",
        "name": "First Bank of Nigeria"
      },
      {
        "code": "033",
        "name": "United Bank for Africa (UBA)"
      },
      {
        "code": "50211",
        "name": "Kuda Microfinance Bank"
      },
      {
        "code": "999992",
        "name": "OPay Digital Services"
      },
      {
        "code": "50515",
        "name": "Moniepoint Microfinance Bank"
      }
    ]
  }
}
```

### `POST /api/v1/payouts/resolve-account`

**Headers:** `Authorization: Bearer <token>`

**Request**

```json
{
  "bank_code": "058",
  "account_number": "0123456789"
}
```

**Response `200`**

```json
{
  "status": true,
  "message": "Bank account resolved",
  "data": {
    "bank_code": "058",
    "bank_name": "Guaranty Trust Bank (GTBank)",
    "account_number": "0123456789",
    "account_name": "CHIDINMA GRACE OKAFOR"
  }
}
```

**Errors**

- `422` — `"account_number must be exactly 10 numeric digits"` or `"bank_code must be 3 to 6 numeric digits"`
- `400` — `"unknown bank_code: 000"`
- `404` — `"bank account could not be resolved"` (mock account `0000000000`)

### `POST /api/v1/payouts`

Debits the user's NGN ledger and starts a bank transfer. Requires KYC. Minimum amount is 100 kobo.

**Headers**

- `Authorization: Bearer <token>`
- `Idempotency-Key: payout-001`

**Request**

```json
{
  "bank_code": "058",
  "account_number": "0123456789",
  "amount_kobo": 5000000,
  "narration": "Transfer"
}
```

`narration` is optional and defaults to `"NGN Bank Payout"`. `idempotency_key` may be sent in the body if the header is omitted.

**Response `201`** (new payout)

```json
{
  "status": true,
  "message": "Payout initiated",
  "data": {
    "payout": {
      "id": "d295900dfc6a45e585f26938ca634724",
      "user_id": "2e3446939e034af6bc3a6f66935ae147",
      "idempotency_key": "payout-001",
      "bank_code": "058",
      "bank_name": "Guaranty Trust Bank (GTBank)",
      "account_number": "0123456789",
      "account_name": "CHIDINMA GRACE OKAFOR",
      "amount_kobo": 5000000,
      "amount_ngn": "50000.00",
      "narration": "Transfer",
      "status": "processing",
      "provider_reference": "mock_nip_3c77175913914cafb575c01ba2f347b6",
      "failure_reason": null,
      "debit_ledger_tx_id": "42f57d744f084b9e81a52028a9d24478",
      "reversal_ledger_tx_id": null,
      "created_at": "2026-12-24T21:29:43.681582155Z",
      "updated_at": "2026-12-24T21:29:43.682246455Z"
    },
    "idempotent_replay": false
  }
}
```

**Response `200`** when the same user replays the same idempotency key: same payout object with `"idempotent_replay": true`. No second debit.

**Errors**

- `400` — `"provide an Idempotency-Key header or idempotency_key field"`
- `400` — `"idempotency_key is required"`
- `400` — `"minimum payout amount is 100 kobo (1.00 NGN)"`
- `403` — `"complete BVN verification before initiating NGN bank payouts"`
- `409` — `"idempotency_key already used by another user"`
- `422` — `"insufficient NGN balance for this payout"`
- `502` — transfer initiation failed after debit; the payout is reversed

### `GET /api/v1/payouts`

Returns up to 50 payouts for the authenticated user, newest first.

**Headers:** `Authorization: Bearer <token>`

**Response `200`**

```json
{
  "status": true,
  "message": "Payouts retrieved",
  "data": {
    "payouts": [
      {
        "id": "d295900dfc6a45e585f26938ca634724",
        "user_id": "2e3446939e034af6bc3a6f66935ae147",
        "idempotency_key": "payout-001",
        "bank_code": "058",
        "bank_name": "Guaranty Trust Bank (GTBank)",
        "account_number": "0123456789",
        "account_name": "CHIDINMA GRACE OKAFOR",
        "amount_kobo": 5000000,
        "amount_ngn": "50000.00",
        "narration": "Transfer",
        "status": "settled",
        "provider_reference": "mock_nip_3c77175913914cafb575c01ba2f347b6",
        "failure_reason": null,
        "debit_ledger_tx_id": "42f57d744f084b9e81a52028a9d24478",
        "reversal_ledger_tx_id": null,
        "created_at": "2026-12-24T21:29:43.681582155Z",
        "updated_at": "2026-12-24T21:29:43.955511824Z"
      }
    ]
  }
}
```

### `GET /api/v1/payouts/{id}`

**Headers:** `Authorization: Bearer <token>`

**Response `200`:** a single payout object (same fields as the list items).

**Errors**

- `404` — `"payout not found"`
- `403` — `"you do not have access to this payout"`

### `POST /api/v1/webhooks/bank-payout`

Provider callback. Verifies `X-Webhook-Signature` with `PAYOUT_WEBHOOK_SECRET`.

- `status: "settled"` marks the payout settled
- `status: "failed"` marks `failed_reversed` and credits the NGN amount back to the user

**Headers:** `X-Webhook-Signature: <hex hmac>`

**Settle request**

```json
{
  "provider_event_id": "pwh_settle_001",
  "provider_reference": "mock_nip_3c77175913914cafb575c01ba2f347b6",
  "status": "settled",
  "failure_reason": null
}
```

**Settle response `200`**

```json
{
  "status": true,
  "message": "Payout webhook processed",
  "data": {
    "id": "d295900dfc6a45e585f26938ca634724",
    "user_id": "2e3446939e034af6bc3a6f66935ae147",
    "idempotency_key": "payout-001",
    "bank_code": "058",
    "bank_name": "Guaranty Trust Bank (GTBank)",
    "account_number": "0123456789",
    "account_name": "CHIDINMA GRACE OKAFOR",
    "amount_kobo": 5000000,
    "amount_ngn": "50000.00",
    "narration": "Transfer",
    "status": "settled",
    "provider_reference": "mock_nip_3c77175913914cafb575c01ba2f347b6",
    "failure_reason": null,
    "debit_ledger_tx_id": "42f57d744f084b9e81a52028a9d24478",
    "reversal_ledger_tx_id": null,
    "created_at": "2026-12-24T21:29:43.681582155Z",
    "updated_at": "2026-12-24T21:29:43.955511824Z"
  }
}
```

**Failure request**

```json
{
  "provider_event_id": "pwh_fail_002",
  "provider_reference": "mock_nip_f5f661d74ec44a5a9eefe145a3ea7bcd",
  "status": "failed",
  "failure_reason": "Beneficiary bank timeout"
}
```

**Failure response `200`**

```json
{
  "status": true,
  "message": "Payout webhook processed",
  "data": {
    "id": "a7cff14e4b6d43e3a1f5761087652804",
    "user_id": "2e3446939e034af6bc3a6f66935ae147",
    "idempotency_key": "payout-002",
    "bank_code": "044",
    "bank_name": "Access Bank",
    "account_number": "1234567890",
    "account_name": "CHIDINMA GRACE OKAFOR",
    "amount_kobo": 3000000,
    "amount_ngn": "30000.00",
    "narration": "Will fail and reverse",
    "status": "failed_reversed",
    "provider_reference": "mock_nip_f5f661d74ec44a5a9eefe145a3ea7bcd",
    "failure_reason": "Beneficiary bank timeout",
    "debit_ledger_tx_id": "74dc6621860944a9b1bde605cc36fb04",
    "reversal_ledger_tx_id": "15dc2ff53ea54ecf97e4475f5885e857",
    "created_at": "2026-12-24T21:29:43.999193404Z",
    "updated_at": "2026-12-24T21:29:44.058912332Z"
  }
}
```

If `failure_reason` is omitted on a failed webhook, the server uses `"bank transfer rejected by recipient bank"`.

**Errors**

- `401` — missing or invalid signature
- `400` — `"invalid payout webhook payload: ..."`
- `404` — `"payout not found for provider_reference: ..."`
- `409` — `"cannot settle a payout that was already failed and reversed"` or `"cannot fail a payout that is already settled"`

---

## Suggested call order

1. `POST /api/v1/auth/register`
2. Read OTP codes from server logs
3. `POST /api/v1/auth/verify-email`
4. `POST /api/v1/auth/verify-phone` → save `data.access_token`
5. `POST /api/v1/kyc/bvn`
6. `GET /api/v1/deposits/quote`
7. `POST /api/v1/deposits/addresses` or `POST /api/v1/dev/simulate-deposit`
8. `GET /api/v1/dashboard`
9. `POST /api/v1/payouts/resolve-account`
10. `POST /api/v1/payouts` with `Idempotency-Key`
11. `POST /api/v1/webhooks/bank-payout` to settle or reverse
