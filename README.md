# Crypto-to-NGN Backend (Rust)

A scalable, best-practices Rust backend for **instant crypto-to-NGN conversion (zero crypto custody)** and **NGN bank payouts**, built with **Axum**, **Tokio**, **SQLx**, and a **double-entry NGN ledger**.

Every external dependency (Email OTP, SMS OTP, BVN KYC, Crypto Off-Ramp, NGN Bank Payouts, Cache) is a **contract** in `src/providers/traits.rs`. A Laravel-style **manager** in `src/providers/manager.rs` registers named drivers for each contract and resolves the active driver from config or at runtime. Mock implementations live in `src/providers/mocks.rs`. The default cache driver is in-memory (`src/providers/cache.rs`). Set `CACHE_DRIVER=redis` and `REDIS_URL` to use the Redis driver.

API reference: [`docs/API.md`](docs/API.md)  
OpenAPI 3.0 spec (Postman / Insomnia / Swagger UI): [`docs/openapi.yaml`](docs/openapi.yaml)

---

## Core Guarantees

- **Zero Crypto Custody**: Incoming crypto deposits (BTC, ETH, USDT-TRC20, USDT-ERC20, USDC-SOL, SOL) are converted straight into NGN on arrival and credited to the user's NGN ledger account. The system never stores crypto balances.
- **Double-Entry NGN Accounting**: All NGN amounts are stored as integer **kobo** (`i64`, 1 NGN = 100 kobo) — never floats. Every credit, debit, and failure reversal writes balanced debit/credit rows in `ledger_entries` against system clearing accounts. Primary IDs are 32-character hyphenless UUIDs.
- **Idempotency & Concurrency Safety**:
  - Crypto deposit webhooks are idempotent on `provider_event_id`.
  - Bank payouts are idempotent on `Idempotency-Key` (header or body).
  - Balance debits use an atomic SQL guard (`WHERE id = ? AND balance_kobo >= ?`) inside a DB transaction to prevent race conditions and overdrafts.
  - Failed bank payouts automatically post a double-entry reversal back to the user's NGN account.
- **KYC Gating**: Users must verify both email and phone OTPs to receive a JWT, and verify their 11-digit BVN before generating deposit addresses or initiating bank payouts. Raw BVNs are never stored — only a keyed SHA-256 hash and the last 4 digits.
- **Encrypted OTP cache**: OTP codes and attempt metadata are encrypted with AES-256-GCM and stored in the cache with a TTL. Successful verification deletes the cache entry immediately.

---

## Architecture

```
src/
├── main.rs               # Entrypoint, tracing, server boot
├── lib.rs                # AppState wiring & router export
├── config.rs             # Environment configuration
├── error.rs              # Global API envelope { status, message, data, errors }
├── domain/               # Money (Kobo), User/KYC, Ledger, Crypto, Payout domain types
├── providers/
│   ├── traits.rs         # Provider contracts (Email, SMS, BVN, CryptoOffRamp, BankPayout, Cache)
│   ├── manager.rs        # Thread-safe ProviderManager + driver type aliases
│   ├── cache.rs          # In-memory and Redis TTL cache drivers
│   ├── mocks.rs          # Deterministic mocks + HMAC-SHA256 webhook verification
│   └── mod.rs            # ProviderRegistry holding one manager per feature
├── repo/                 # SQLx repositories (users, double-entry ledger, crypto, payouts)
├── services/             # Business logic (auth, otp_store, kyc, dashboard, deposits, payouts)
└── api/
    ├── dto/              # Request/response DTOs grouped by auth, kyc, dashboard, deposits, payouts
    ├── response.rs       # Standard ApiResponse envelope
    ├── validation.rs     # Field-level validators and field-keyed error maps
    ├── extract.rs        # JSON/query extractors that return 422 envelopes
    └── routes/           # Axum handlers grouped by the same domains
docs/
├── API.md                # Human-readable endpoint documentation
└── openapi.yaml          # OpenAPI 3.0 specification
migrations/               # SQLite migrations (auto-applied on startup & tests)
migrations_postgres/      # Production PostgreSQL equivalent schema
tests/end_to_end.rs       # Full HTTP end-to-end integration tests
```

The running server currently uses **SQLite** (`DATABASE_URL=sqlite://crypto_ngn.db?mode=rwc`). SQLite is a full relational database: the schema includes users, KYC, the double-entry ledger, deposits, and payouts. OTP codes are not stored in the database; they live in the encrypted TTL cache. `migrations_postgres/` is the production PostgreSQL equivalent; the application is not wired to Postgres yet.

---

## Run on your PC

These steps start the API on Windows, macOS, or Linux. You need Git, a C compiler toolchain, and current stable Rust.

### 1. Install Git

- **Windows:** install [Git for Windows](https://git-scm.com/download/win), then open **PowerShell**.
- **macOS:** `xcode-select --install` (includes Git), or install Git from [git-scm.com](https://git-scm.com/download/mac).
- **Linux (Debian/Ubuntu):** `sudo apt update && sudo apt install -y git curl build-essential pkg-config`

### 2. Install Rust and Cargo with rustup

Use current stable Rust. Older toolchains (for example 1.83) cannot compile some current crate releases.

**Windows (PowerShell)**

1. Download and run [rustup-init.exe](https://win.rustup.rs/x86_64), or:
   ```powershell
   winget install --id Rustlang.Rustup
   ```
2. Accept the default install.
3. Close PowerShell and open a new window so `PATH` includes `%USERPROFILE%\.cargo\bin`.
4. Confirm:
   ```powershell
   rustc --version
   cargo --version
   ```

If the linker is missing, install [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the **Desktop development with C++** workload.

**macOS (Terminal)**

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
rustc --version
cargo --version
```

**Linux (Terminal)**

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
rustc --version
cargo --version
```

### 3. Clone the repository

**Windows (PowerShell)**

```powershell
git clone https://github.com/Kaytwolea/rust-backend.git
cd rust-backend
```

**macOS / Linux**

```bash
git clone https://github.com/Kaytwolea/rust-backend.git
cd rust-backend
```

### 4. Copy and configure `.env`

**Windows (PowerShell)**

```powershell
Copy-Item .env.example .env
notepad .env
```

**macOS / Linux**

```bash
cp .env.example .env
nano .env   # or your editor of choice
```

Default local values:

| Variable | Purpose |
| --- | --- |
| `HOST` / `PORT` | Bind address. Default `0.0.0.0:8080`. |
| `DATABASE_URL` | SQLite file. Default `sqlite://crypto_ngn.db?mode=rwc`. |
| `JWT_SECRET` | HMAC secret for access tokens. Change this outside local development. |
| `JWT_TTL_SECONDS` | Token lifetime. Default `86400`. |
| `CRYPTO_WEBHOOK_SECRET` | HMAC secret for `X-Webhook-Signature` on crypto deposit webhooks. |
| `PAYOUT_WEBHOOK_SECRET` | HMAC secret for `X-Webhook-Signature` on bank payout webhooks. |
| `OTP_TTL_SECONDS` | OTP cache lifetime. Default `600` (10 minutes). |
| `OTP_MAX_ATTEMPTS` | Failed OTP attempts before the cached code is deleted. Default `5`. |
| `OTP_ENCRYPTION_KEY` | Secret used to derive the AES-256-GCM key for cached OTPs. Change this outside local development. A 64-character hex value is used as a raw 32-byte key. |
| `ALLOW_DEV_ENDPOINTS` | Enables `POST /api/v1/dev/simulate-deposit`. Keep `true` locally. |
| `EMAIL_DRIVER` | Active email driver. Default `mock`. |
| `SMS_DRIVER` | Active SMS driver. Default `mock`. |
| `BVN_DRIVER` | Active BVN driver. Default `mock`. Registered demo drivers: `mock`, `mock_alt`. |
| `CRYPTO_DRIVER` | Active crypto off-ramp driver. Default `mock`. |
| `PAYOUT_DRIVER` | Active bank payout driver. Default `mock`. |
| `CACHE_DRIVER` | Active cache driver. Default `memory`. Set `redis` to use `RedisCacheProvider`. |
| `REDIS_URL` | Redis connection URL, for example `redis://127.0.0.1:6379`. Required when `CACHE_DRIVER=redis`. If set, the Redis driver is also registered alongside `memory`. |
| `RUST_LOG` | Log filter. Mock OTP codes are printed at `info`. |

SQLite migrations run automatically on startup. You do not need a separate database server for local use.

### 5. Run the server

From the repository root, on every platform:

```bash
cargo run
```

The first compile downloads crates and can take a few minutes. When it is ready you should see:

```text
starting crypto-ngn-backend server addr=0.0.0.0:8080
```

Leave this terminal open while you use the API.

### 6. Check `/health`

Open a second terminal.

**Windows (PowerShell)**

```powershell
Invoke-RestMethod http://localhost:8080/health
Invoke-RestMethod http://localhost:8080/ready
```

**macOS / Linux**

```bash
curl -s http://localhost:8080/health
curl -s http://localhost:8080/ready
```

Expected health body:

```json
{
  "status": true,
  "message": "Service is healthy",
  "data": { "status": "ok", "service": "crypto-ngn-backend" },
  "errors": null
}
```

`/ready` returns `data.status` `"ready"` when SQLite is reachable. Every endpoint uses the same `{ status, message, data, errors }` envelope.

### 7. Run tests

Stop the server first if you want a clean terminal, or use another terminal:

```bash
cargo test
```

This runs unit tests and the HTTP end-to-end suite in `tests/end_to_end.rs` against an in-memory SQLite database and the in-memory cache. Tests do not require a live Redis server.

Optional extra checks:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

### 8. Run with Docker

Install [Docker Desktop](https://www.docker.com/products/docker-desktop/) (Windows/macOS) or Docker Engine + Compose (Linux). Then from the repository root:

```bash
docker compose up --build
```

The API listens on `http://localhost:8080`. Compose starts `redis:7-alpine`, sets `CACHE_DRIVER=redis` and `REDIS_URL=redis://redis:6379`, and stores the SQLite file in the `api_data` volume.

Check health:

```bash
curl -s http://localhost:8080/health
```

Stop with `Ctrl+C`, or `docker compose down`.

A Postgres container is available behind the `postgres` Compose profile (`docker compose --profile postgres up`) for schema work with `migrations_postgres/`. The API process still uses SQLite until Postgres support is wired in.

### 9. Call the API

- Human docs: [`docs/API.md`](docs/API.md)
- Importable spec: [`docs/openapi.yaml`](docs/openapi.yaml)

In Postman or Insomnia: **Import** → choose `docs/openapi.yaml`.  
In Swagger UI: load the same file, or paste its contents.

Mock OTP codes appear in the server logs after register / resend.

---

## Provider contracts and managers

Each external feature uses a contract + manager pair:

| Feature | Contract | Manager | Default driver env var |
| --- | --- | --- | --- |
| Email OTP | `EmailProvider` | `EmailManager` | `EMAIL_DRIVER` |
| SMS OTP | `SmsProvider` | `SmsManager` | `SMS_DRIVER` |
| BVN KYC | `BvnProvider` | `BvnManager` | `BVN_DRIVER` |
| Crypto off-ramp | `CryptoOffRampProvider` | `CryptoOffRampManager` | `CRYPTO_DRIVER` |
| Bank payouts | `BankPayoutProvider` | `BankPayoutManager` | `PAYOUT_DRIVER` |
| Cache | `CacheProvider` | `CacheManager` | `CACHE_DRIVER` |

Email, SMS, BVN, crypto, and payout env vars default to `mock`. `CACHE_DRIVER` defaults to `memory`. The `memory` cache driver is always registered so local `cargo test` runs without Redis. When `REDIS_URL` is set, or when `CACHE_DRIVER=redis`, `RedisCacheProvider` is registered as `redis`. Services resolve the active driver through the manager:

```rust
self.providers.bvn.default()?.lookup_bvn(bvn).await?;
self.providers.bvn.driver("mock_alt")?.lookup_bvn(bvn).await?;
```

`available_drivers()` lists registered names. An unknown name returns a validation error.

### Add a second BVN provider

BVN already ships with two mock drivers: `mock` and `mock_alt`. To add a real provider such as Dojah:

1. Implement the contract, including `driver_name()`:

```rust
#[async_trait]
impl BvnProvider for DojahBvnProvider {
    fn driver_name(&self) -> &'static str {
        "dojah"
    }

    async fn lookup_bvn(&self, bvn: &str) -> AppResult<BvnDetails> {
        // call Dojah, map the response into BvnDetails
        todo!()
    }
}
```

2. Register it next to the existing drivers in `ProviderRegistry::mocked` (`src/providers/mod.rs`):

```rust
bvn.register("mock", Arc::new(MockBvnProvider) as Arc<dyn BvnProvider>);
bvn.register("mock_alt", Arc::new(MockAltBvnProvider) as Arc<dyn BvnProvider>);
bvn.register("dojah", Arc::new(DojahBvnProvider::new(...)) as Arc<dyn BvnProvider>);
```

3. Switch the default driver in `.env` and restart:

```bash
BVN_DRIVER=mock_alt
# or
BVN_DRIVER=dojah
```

4. Or select a driver at runtime without changing the default:

```rust
let details = providers.bvn.driver("mock_alt")?.lookup_bvn("22234567891").await?;
```

The same pattern applies to email, SMS, crypto, and payouts. After registration, services, repositories, and HTTP handlers stay unchanged.

## Swapping Mock Providers for Real Providers

1. Implement the relevant contract from `src/providers/traits.rs`:
   - `EmailProvider` (e.g., Resend, Postmark, SES)
   - `SmsProvider` (e.g., Termii, Twilio)
   - `BvnProvider` (e.g., Dojah, Prembly, SmileID, Mono)
   - `CryptoOffRampProvider` (e.g., Yellow Card, Quidax, Busha, Fireblocks + OTC)
   - `BankPayoutProvider` (e.g., Paystack Transfers, Flutterwave, Monnify, NIBSS)
2. Register the implementation on the matching manager in `ProviderRegistry`.
3. Set the feature env var (`EMAIL_DRIVER`, `SMS_DRIVER`, `BVN_DRIVER`, `CRYPTO_DRIVER`, `PAYOUT_DRIVER`) to the registered driver name.
4. Zero changes are required in `src/services/`, `src/repo/`, or `src/api/`.

---

## API Endpoints

Full request/response examples, headers, and error codes are in [`docs/API.md`](docs/API.md).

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
  -d '{"phone":"+2348012345678","code":"<SMS_OTP>"}' | jq -r '.data.access_token')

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

On Windows PowerShell, replace `curl` with `curl.exe` if `curl` is aliased to `Invoke-WebRequest`, and use `ConvertFrom-Json` instead of `jq` if needed.
