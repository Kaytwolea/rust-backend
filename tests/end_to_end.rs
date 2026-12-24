use axum::{
    body::Body,
    http::{Method, Request, StatusCode},
    Router,
};
use crypto_ngn_backend::{
    build_router,
    config::AppConfig,
    ids::is_hyphenless_uuid_v7,
    providers::{mocks::compute_hmac_sha256_hex, ProviderRegistry},
    AppState,
};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

async fn setup_test_app() -> (Router, AppState) {
    let config = AppConfig::for_test();
    let providers = ProviderRegistry::mocked(&config)
        .await
        .expect("failed to initialize providers");
    let state = AppState::new(config, providers)
        .await
        .expect("failed to initialize test app state");
    let router = build_router(state.clone());
    (router, state)
}

async fn send_json(
    app: &Router,
    method: Method,
    uri: &str,
    bearer: Option<&str>,
    extra_headers: &[(&str, &str)],
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(token) = bearer {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    for (k, v) in extra_headers {
        builder = builder.header(*k, *v);
    }
    let req = match body {
        Some(v) => builder
            .header("content-type", "application/json")
            .body(Body::from(v.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    };

    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&bytes)
        .unwrap_or_else(|_| json!({ "raw": String::from_utf8_lossy(&bytes).to_string() }));
    (status, json)
}

fn assert_hyphenless_id(value: &Value) {
    let id = value.as_str().expect("id should be a string");
    assert!(
        is_hyphenless_uuid_v7(id),
        "expected 32-char lowercase hyphenless UUID v7, got {id}"
    );
}

fn assert_envelope_keys(body: &Value) {
    let object = body.as_object().expect("response should be a JSON object");
    let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        ["data", "message", "status"],
        "unexpected envelope: {body}"
    );
}

fn assert_success_envelope(body: &Value) {
    assert_envelope_keys(body);
    assert_eq!(body["status"], true, "expected success envelope: {body}");
    assert!(body["message"].as_str().is_some());
    assert!(body.get("data").is_some());
}

fn data(body: &Value) -> &Value {
    assert_success_envelope(body);
    &body["data"]
}

fn assert_error_envelope(body: &Value) {
    assert_envelope_keys(body);
    assert_eq!(body["status"], false, "expected error envelope: {body}");
    assert!(body["message"].as_str().is_some());
    assert!(body["data"].is_null());
}

#[tokio::test]
async fn health_and_readiness_endpoints_work() {
    let (app, _) = setup_test_app().await;

    let req = Request::builder()
        .method(Method::GET)
        .uri("/health")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(resp.headers().contains_key("x-request-id"));
    let health_body: Value =
        serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(data(&health_body)["status"], "ok");
    assert_eq!(data(&health_body)["service"], "crypto-ngn-backend");

    let (ready_status, ready_body) = send_json(&app, Method::GET, "/ready", None, &[], None).await;
    assert_eq!(ready_status, StatusCode::OK);
    assert_eq!(data(&ready_body)["status"], "ready");
}

#[tokio::test]
async fn full_onboarding_bvn_crypto_deposit_and_ngn_payout_lifecycle() {
    let (app, state) = setup_test_app().await;
    let notifications = state
        .providers
        .mock_notifications
        .clone()
        .expect("mock notification store should be present");

    let email = "temi@example.com";
    let phone = "+2348012345678";

    // 1. Register user
    let (status, reg_body) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        &[],
        Some(json!({ "email": email, "phone": phone })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "register failed: {reg_body}");
    assert_hyphenless_id(&data(&reg_body)["user"]["id"]);
    assert_eq!(data(&reg_body)["user"]["email_verified"], false);
    assert_eq!(data(&reg_body)["user"]["phone_verified"], false);
    assert_eq!(data(&reg_body)["user"]["status"], "active");
    assert!(data(&reg_body)["user"]["first_name"].is_null());
    assert!(data(&reg_body)["user"]["last_name"].is_null());
    assert!(data(&reg_body)["user"]["last_login_at"].is_null());
    assert!(data(&reg_body)["user"]["email_verified_at"].is_null());
    assert!(data(&reg_body)["user"]["phone_verified_at"].is_null());

    // 2. Verify email OTP (should not issue JWT yet because phone is unverified)
    let email_otp = notifications
        .last_email_otp(email)
        .expect("email OTP should have been sent");
    let (status, email_ver) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/verify-email",
        None,
        &[],
        Some(json!({ "email": email, "code": email_otp })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(data(&email_ver)["user"]["email_verified"], true);
    assert!(data(&email_ver)["user"]["email_verified_at"].is_string());
    assert!(data(&email_ver)["user"]["last_login_at"].is_null());
    assert!(data(&email_ver)["access_token"].is_null());

    // 3. Verify phone OTP -> should now issue JWT
    let sms_otp = notifications
        .last_sms_otp(phone)
        .expect("SMS OTP should have been sent");
    let (status, phone_ver) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/verify-phone",
        None,
        &[],
        Some(json!({ "phone": phone, "code": sms_otp })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(data(&phone_ver)["user"]["phone_verified"], true);
    assert!(data(&phone_ver)["user"]["phone_verified_at"].is_string());
    assert!(data(&phone_ver)["user"]["last_login_at"].is_string());
    assert_eq!(data(&phone_ver)["user"]["status"], "active");
    let token = data(&phone_ver)["access_token"]
        .as_str()
        .expect("JWT access token should be returned once both email and phone are verified")
        .to_string();

    // 4. Confirm KYC gate blocks deposit address generation before BVN submission
    let (status, kyc_err) = send_json(
        &app,
        Method::POST,
        "/api/v1/deposits/addresses",
        Some(&token),
        &[],
        Some(json!({ "asset": "USDT", "network": "TRC20" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_error_envelope(&kyc_err);
    assert_eq!(
        kyc_err["message"],
        "complete BVN verification before generating crypto deposit addresses"
    );

    // 5. Submit BVN -> retrieve mocked KYC details
    let (status, bvn_body) = send_json(
        &app,
        Method::POST,
        "/api/v1/kyc/bvn",
        Some(&token),
        &[],
        Some(json!({ "bvn": "22234567891" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "BVN failed: {bvn_body}");
    assert_eq!(data(&bvn_body)["verified"], true);
    assert_hyphenless_id(&data(&bvn_body)["profile"]["id"]);
    assert_hyphenless_id(&data(&bvn_body)["profile"]["user_id"]);
    assert_eq!(data(&bvn_body)["profile"]["bvn_last4"], "7891");
    assert!(!data(&bvn_body)["full_name"].as_str().unwrap().is_empty());
    assert!(!data(&bvn_body)["profile"]["first_name"]
        .as_str()
        .unwrap()
        .is_empty());
    assert!(!data(&bvn_body)["profile"]["last_name"]
        .as_str()
        .unwrap()
        .is_empty());

    // 6. Check dashboard reflects KYC verified & 0.00 NGN balance
    let (status, dash) = send_json(
        &app,
        Method::GET,
        "/api/v1/dashboard",
        Some(&token),
        &[],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_hyphenless_id(&data(&dash)["user"]["id"]);
    assert_eq!(data(&dash)["user"]["kyc_verified"], true);
    assert_eq!(data(&dash)["user"]["status"], "active");
    assert_eq!(
        data(&dash)["user"]["first_name"],
        data(&bvn_body)["profile"]["first_name"]
    );
    assert_eq!(
        data(&dash)["user"]["last_name"],
        data(&bvn_body)["profile"]["last_name"]
    );
    assert!(data(&dash)["user"]["last_login_at"].is_string());
    assert!(data(&dash)["user"]["email_verified_at"].is_string());
    assert!(data(&dash)["user"]["phone_verified_at"].is_string());
    assert_eq!(data(&dash)["ngn_balance_kobo"], 0);
    assert_eq!(data(&dash)["ngn_balance"], "0.00");
    assert_eq!(
        data(&dash)["crypto_custody_policy"],
        "zero_custody_instant_ngn_conversion"
    );
    assert!(
        data(&dash)["supported_crypto_assets"]
            .as_array()
            .unwrap()
            .len()
            >= 5
    );

    // 7. Get quote & generate crypto deposit address for USDT on TRC20
    let (status, quote) = send_json(
        &app,
        Method::GET,
        "/api/v1/deposits/quote?asset=USDT&network=TRC20&amount=100.00",
        None,
        &[],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // 100 USDT * 1580.00 NGN = 158,000.00 NGN = 15,800,000 kobo
    assert_eq!(data(&quote)["estimated_ngn_kobo"], 15_800_000);
    assert_eq!(data(&quote)["estimated_ngn"], "158000.00");

    let (status, addr_body) = send_json(
        &app,
        Method::POST,
        "/api/v1/deposits/addresses",
        Some(&token),
        &[],
        Some(json!({ "asset": "USDT", "network": "TRC20" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_hyphenless_id(&data(&addr_body)["id"]);
    assert_hyphenless_id(&data(&addr_body)["user_id"]);
    let deposit_address = data(&addr_body)["address"].as_str().unwrap().to_string();
    assert!(deposit_address.starts_with('T'));

    // 8. Reject unsigned/invalid webhook signature
    let webhook_payload = json!({
        "provider_event_id": "evt_usdt_001",
        "deposit_address": deposit_address,
        "asset": "USDT",
        "network": "TRC20",
        "crypto_amount": "100.00",
        "tx_hash": "0xabc123def456",
        "rate_ngn_per_unit": "1580.00",
        "ngn_amount_kobo": 15_800_000
    });
    let raw_bytes = serde_json::to_vec(&webhook_payload).unwrap();

    let (status, bad_sig_body) = send_json(
        &app,
        Method::POST,
        "/api/v1/webhooks/crypto-deposit",
        None,
        &[("x-webhook-signature", "deadbeef")],
        Some(webhook_payload.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_error_envelope(&bad_sig_body);
    assert_eq!(bad_sig_body["message"], "invalid webhook signature");

    // 9. Send properly signed incoming crypto deposit webhook -> instant NGN credit
    let valid_sig = compute_hmac_sha256_hex(&state.config.crypto_webhook_secret, &raw_bytes);
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/webhooks/crypto-deposit")
        .header("content-type", "application/json")
        .header("x-webhook-signature", &valid_sig)
        .body(Body::from(raw_bytes.clone()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let wh_body: Value =
        serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(data(&wh_body)["idempotent_replay"], false);
    assert_hyphenless_id(&data(&wh_body)["deposit"]["id"]);
    assert_hyphenless_id(&data(&wh_body)["deposit"]["ledger_transaction_id"]);
    assert_eq!(data(&wh_body)["deposit"]["ngn_amount_kobo"], 15_800_000);
    assert_eq!(
        data(&wh_body)["deposit"]["status"],
        "converted_and_credited"
    );

    // 10. Replay the exact same webhook -> must be idempotent (no double credit)
    let replay_req = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/webhooks/crypto-deposit")
        .header("content-type", "application/json")
        .header("x-webhook-signature", &valid_sig)
        .body(Body::from(raw_bytes))
        .unwrap();
    let replay_resp = app.clone().oneshot(replay_req).await.unwrap();
    assert_eq!(replay_resp.status(), StatusCode::OK);
    let replay_body: Value =
        serde_json::from_slice(&replay_resp.into_body().collect().await.unwrap().to_bytes())
            .unwrap();
    assert_eq!(data(&replay_body)["idempotent_replay"], true);

    // Verify dashboard balance is exactly 158,000.00 NGN (not 316,000.00!)
    let (status, dash_after_dep) = send_json(
        &app,
        Method::GET,
        "/api/v1/dashboard",
        Some(&token),
        &[],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(data(&dash_after_dep)["ngn_balance_kobo"], 15_800_000);
    assert_eq!(data(&dash_after_dep)["ngn_balance"], "158000.00");
    assert_eq!(
        data(&dash_after_dep)["recent_transactions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_hyphenless_id(&data(&dash_after_dep)["recent_transactions"][0]["entry_id"]);
    assert_hyphenless_id(&data(&dash_after_dep)["recent_transactions"][0]["transaction_id"]);

    // 11. List banks & resolve bank account
    let (status, banks_body) =
        send_json(&app, Method::GET, "/api/v1/payouts/banks", None, &[], None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(data(&banks_body)["banks"].as_array().unwrap().len() >= 5);

    let (status, resolved) = send_json(
        &app,
        Method::POST,
        "/api/v1/payouts/resolve-account",
        Some(&token),
        &[],
        Some(json!({ "bank_code": "058", "account_number": "0123456789" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(data(&resolved)["bank_name"], "Guaranty Trust Bank (GTBank)");
    assert!(!data(&resolved)["account_name"].as_str().unwrap().is_empty());

    // 12. Initiate NGN payout of 50,000.00 NGN (5,000,000 kobo)
    let (status, payout1) = send_json(
        &app,
        Method::POST,
        "/api/v1/payouts",
        Some(&token),
        &[("idempotency-key", "payout-key-001")],
        Some(json!({
            "bank_code": "058",
            "account_number": "0123456789",
            "amount_kobo": 5_000_000,
            "narration": "Rent payment"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "payout failed: {payout1}");
    assert_eq!(data(&payout1)["idempotent_replay"], false);
    assert_eq!(data(&payout1)["payout"]["status"], "processing");
    assert_hyphenless_id(&data(&payout1)["payout"]["id"]);
    assert_hyphenless_id(&data(&payout1)["payout"]["debit_ledger_tx_id"]);
    let payout1_id = data(&payout1)["payout"]["id"].as_str().unwrap().to_string();
    let payout1_ref = data(&payout1)["payout"]["provider_reference"]
        .as_str()
        .unwrap()
        .to_string();

    // 13. Replay same payout idempotency key -> returns same payout, no double debit
    let (status, payout1_replay) = send_json(
        &app,
        Method::POST,
        "/api/v1/payouts",
        Some(&token),
        &[("idempotency-key", "payout-key-001")],
        Some(json!({
            "bank_code": "058",
            "account_number": "0123456789",
            "amount_kobo": 5_000_000,
            "narration": "Rent payment"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(data(&payout1_replay)["idempotent_replay"], true);
    assert_eq!(data(&payout1_replay)["payout"]["id"], payout1_id);

    // Balance should now be 15,800,000 - 5,000,000 = 10,800,000 kobo (108,000.00 NGN)
    let (_, dash_after_p1) = send_json(
        &app,
        Method::GET,
        "/api/v1/dashboard",
        Some(&token),
        &[],
        None,
    )
    .await;
    assert_eq!(data(&dash_after_p1)["ngn_balance_kobo"], 10_800_000);

    // 14. Attempt payout exceeding balance -> rejected with 422 INSUFFICIENT_FUNDS
    let (status, insuff_body) = send_json(
        &app,
        Method::POST,
        "/api/v1/payouts",
        Some(&token),
        &[("idempotency-key", "payout-key-too-big")],
        Some(json!({
            "bank_code": "058",
            "account_number": "0123456789",
            "amount_kobo": 99_000_000,
            "narration": "Too large"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_error_envelope(&insuff_body);
    assert_eq!(
        insuff_body["message"],
        "insufficient NGN balance for this payout"
    );

    // 15. Settle payout 1 via signed webhook
    let settle_event = json!({
        "provider_event_id": "pwh_settle_001",
        "provider_reference": payout1_ref,
        "status": "settled",
        "failure_reason": null
    });
    let settle_bytes = serde_json::to_vec(&settle_event).unwrap();
    let settle_sig = compute_hmac_sha256_hex(&state.config.payout_webhook_secret, &settle_bytes);
    let settle_req = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/webhooks/bank-payout")
        .header("content-type", "application/json")
        .header("x-webhook-signature", &settle_sig)
        .body(Body::from(settle_bytes))
        .unwrap();
    let settle_resp = app.clone().oneshot(settle_req).await.unwrap();
    assert_eq!(settle_resp.status(), StatusCode::OK);
    let settled_payout: Value =
        serde_json::from_slice(&settle_resp.into_body().collect().await.unwrap().to_bytes())
            .unwrap();
    assert_eq!(data(&settled_payout)["status"], "settled");

    // 16. Initiate payout 2 (30,000.00 NGN) and simulate bank failure webhook -> balance reversed!
    let (status, payout2) = send_json(
        &app,
        Method::POST,
        "/api/v1/payouts",
        Some(&token),
        &[("idempotency-key", "payout-key-002")],
        Some(json!({
            "bank_code": "044",
            "account_number": "1234567890",
            "amount_kobo": 3_000_000,
            "narration": "Will fail and reverse"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let payout2_ref = data(&payout2)["payout"]["provider_reference"]
        .as_str()
        .unwrap()
        .to_string();

    // Balance temporarily drops to 7,800,000 kobo
    let (_, dash_mid) = send_json(
        &app,
        Method::GET,
        "/api/v1/dashboard",
        Some(&token),
        &[],
        None,
    )
    .await;
    assert_eq!(data(&dash_mid)["ngn_balance_kobo"], 7_800_000);

    // Trigger failure webhook
    let fail_event = json!({
        "provider_event_id": "pwh_fail_002",
        "provider_reference": payout2_ref,
        "status": "failed",
        "failure_reason": "Beneficiary bank timeout"
    });
    let fail_bytes = serde_json::to_vec(&fail_event).unwrap();
    let fail_sig = compute_hmac_sha256_hex(&state.config.payout_webhook_secret, &fail_bytes);
    let fail_req = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/webhooks/bank-payout")
        .header("content-type", "application/json")
        .header("x-webhook-signature", &fail_sig)
        .body(Body::from(fail_bytes))
        .unwrap();
    let fail_resp = app.clone().oneshot(fail_req).await.unwrap();
    assert_eq!(fail_resp.status(), StatusCode::OK);
    let failed_payout: Value =
        serde_json::from_slice(&fail_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(data(&failed_payout)["status"], "failed_reversed");
    assert_hyphenless_id(&data(&failed_payout)["id"]);
    assert_hyphenless_id(&data(&failed_payout)["reversal_ledger_tx_id"]);

    // Balance is restored back to 10,800,000 kobo (108,000.00 NGN)
    let (_, dash_final) = send_json(
        &app,
        Method::GET,
        "/api/v1/dashboard",
        Some(&token),
        &[],
        None,
    )
    .await;
    assert_eq!(data(&dash_final)["ngn_balance_kobo"], 10_800_000);
    assert_eq!(data(&dash_final)["ngn_balance"], "108000.00");

    // 17. Verify double-entry accounting invariant: total debits == total credits across all ledger_entries
    let (total_debits, total_credits): (i64, i64) = sqlx::query_as(
        r#"
        SELECT
            COALESCE(SUM(CASE WHEN direction = 'debit' THEN amount_kobo ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN direction = 'credit' THEN amount_kobo ELSE 0 END), 0)
        FROM ledger_entries
        "#,
    )
    .fetch_one(&state.pool)
    .await
    .unwrap();
    assert_eq!(total_debits, total_credits);
    assert!(total_debits > 0);

    // 18. Every generated primary ID is a hyphenless 32-char UUID v7.
    let primary_ids: Vec<String> = sqlx::query_scalar(
        r#"
        SELECT id FROM users
        UNION ALL SELECT id FROM kyc_profiles
        UNION ALL SELECT id FROM ledger_accounts
        UNION ALL SELECT id FROM ledger_transactions
        UNION ALL SELECT id FROM ledger_entries
        UNION ALL SELECT id FROM crypto_deposit_addresses
        UNION ALL SELECT id FROM crypto_deposits
        UNION ALL SELECT id FROM bank_payouts
        "#,
    )
    .fetch_all(&state.pool)
    .await
    .unwrap();
    assert!(!primary_ids.is_empty());
    for id in primary_ids {
        if id == "00000000000000000000000000000001" || id == "00000000000000000000000000000002" {
            continue;
        }
        assert!(
            is_hyphenless_uuid_v7(&id),
            "stored primary id is not a hyphenless UUID v7: {id}"
        );
    }

    // 19. KYC profile endpoint returns the same populated user identity fields.
    let (status, profile_body) = send_json(
        &app,
        Method::GET,
        "/api/v1/kyc/profile",
        Some(&token),
        &[],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        data(&profile_body)["profile"]["first_name"],
        data(&dash)["user"]["first_name"]
    );
    assert_eq!(
        data(&profile_body)["profile"]["last_name"],
        data(&dash)["user"]["last_name"]
    );
}

#[tokio::test]
async fn dev_simulate_deposit_endpoint_works() {
    let (app, state) = setup_test_app().await;
    let notifications = state.providers.mock_notifications.clone().unwrap();

    let email = "dev@example.com";
    let phone = "+2348099988877";
    send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        &[],
        Some(json!({ "email": email, "phone": phone })),
    )
    .await;
    send_json(
        &app,
        Method::POST,
        "/api/v1/auth/verify-email",
        None,
        &[],
        Some(json!({ "email": email, "code": notifications.last_email_otp(email).unwrap() })),
    )
    .await;
    let (_, pv) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/verify-phone",
        None,
        &[],
        Some(json!({ "phone": phone, "code": notifications.last_sms_otp(phone).unwrap() })),
    )
    .await;
    let token = data(&pv)["access_token"].as_str().unwrap();

    send_json(
        &app,
        Method::POST,
        "/api/v1/kyc/bvn",
        Some(token),
        &[],
        Some(json!({ "bvn": "22299988877" })),
    )
    .await;

    // Simulate a 0.01 BTC deposit (rate = 145,000,000.00 NGN/BTC -> 1,450,000.00 NGN = 145,000,000 kobo)
    let (status, sim) = send_json(
        &app,
        Method::POST,
        "/api/v1/dev/simulate-deposit",
        Some(token),
        &[],
        Some(json!({
            "asset": "BTC",
            "network": "BITCOIN",
            "crypto_amount": "0.01"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "simulate deposit failed: {sim}");
    assert_hyphenless_id(&data(&sim)["deposit"]["id"]);
    assert_eq!(data(&sim)["deposit"]["ngn_amount_kobo"], 145_000_000);
    assert_eq!(data(&sim)["deposit"]["ngn_amount"], "1450000.00");
}

#[tokio::test]
async fn validation_errors_use_message_envelope() {
    let (app, state) = setup_test_app().await;
    let notifications = state.providers.mock_notifications.clone().unwrap();

    let (status, missing) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        &[],
        Some(json!({ "email": "user@example.com" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_error_envelope(&missing);
    assert_eq!(missing["message"], "missing field `phone`");

    let (status, invalid) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        &[],
        Some(json!({ "email": "not-an-email", "phone": "123" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_error_envelope(&invalid);
    let invalid_message = invalid["message"].as_str().unwrap();
    assert!(invalid_message.contains("invalid email address"));
    assert!(invalid_message.contains("invalid phone number"));

    let (status, quote_err) = send_json(
        &app,
        Method::GET,
        "/api/v1/deposits/quote?asset=USDT",
        None,
        &[],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_error_envelope(&quote_err);
    assert!(quote_err["message"]
        .as_str()
        .unwrap()
        .contains("missing field"));

    let email = "validate@example.com";
    let phone = "+2348011112233";
    send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        &[],
        Some(json!({ "email": email, "phone": phone })),
    )
    .await;
    send_json(
        &app,
        Method::POST,
        "/api/v1/auth/verify-email",
        None,
        &[],
        Some(json!({ "email": email, "code": notifications.last_email_otp(email).unwrap() })),
    )
    .await;
    let (_, phone_ver) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/verify-phone",
        None,
        &[],
        Some(json!({ "phone": phone, "code": notifications.last_sms_otp(phone).unwrap() })),
    )
    .await;
    let token = data(&phone_ver)["access_token"].as_str().unwrap();

    let (status, bvn_err) = send_json(
        &app,
        Method::POST,
        "/api/v1/kyc/bvn",
        Some(token),
        &[],
        Some(json!({ "bvn": "123" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_error_envelope(&bvn_err);
    assert_eq!(bvn_err["message"], "BVN must be exactly 11 numeric digits");

    send_json(
        &app,
        Method::POST,
        "/api/v1/kyc/bvn",
        Some(token),
        &[],
        Some(json!({ "bvn": "22234567891" })),
    )
    .await;

    let (status, payout_err) = send_json(
        &app,
        Method::POST,
        "/api/v1/payouts",
        Some(token),
        &[("idempotency-key", "bad-payout")],
        Some(json!({
            "bank_code": "58",
            "account_number": "123",
            "amount_kobo": 0
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_error_envelope(&payout_err);
    let payout_message = payout_err["message"].as_str().unwrap();
    assert!(payout_message.contains("bank_code must be 3 to 6 numeric digits"));
    assert!(payout_message.contains("account_number must be exactly 10 numeric digits"));
    assert!(payout_message.contains("amount_kobo must be greater than zero"));
}
