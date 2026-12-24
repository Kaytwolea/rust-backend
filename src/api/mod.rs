pub mod auth_extractor;
pub mod dto;
pub mod extract;
pub mod response;
pub mod routes;
pub mod validation;

use axum::{
    http::HeaderName,
    routing::{get, post},
    Router,
};
use tower::ServiceBuilder;
use tower_http::{
    cors::CorsLayer,
    request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer},
    trace::TraceLayer,
};

use crate::{api::routes as r, AppState};

pub fn build_router(state: AppState) -> Router {
    let x_request_id = HeaderName::from_static("x-request-id");

    let v1 = Router::new()
        // Auth & onboarding
        .route("/auth/register", post(r::auth::register))
        .route("/auth/verify-email", post(r::auth::verify_email))
        .route("/auth/verify-phone", post(r::auth::verify_phone))
        .route("/auth/resend-otp", post(r::auth::resend_otp))
        // BVN KYC
        .route("/kyc/bvn", post(r::kyc::submit_bvn))
        .route("/kyc/profile", get(r::kyc::get_profile))
        // Dashboard
        .route("/dashboard", get(r::dashboard::get_dashboard))
        // Crypto deposits (zero custody -> instant NGN conversion)
        .route("/deposits/assets", get(r::deposits::list_assets))
        .route("/deposits/quote", get(r::deposits::quote))
        .route(
            "/deposits/addresses",
            post(r::deposits::create_deposit_address).get(r::deposits::list_deposit_addresses),
        )
        .route("/deposits", get(r::deposits::list_deposits))
        // NGN bank payouts
        .route("/payouts/banks", get(r::payouts::list_banks))
        .route(
            "/payouts/resolve-account",
            post(r::payouts::resolve_account),
        )
        .route(
            "/payouts",
            post(r::payouts::initiate_payout).get(r::payouts::list_payouts),
        )
        .route("/payouts/{id}", get(r::payouts::get_payout))
        // Provider webhooks
        .route(
            "/webhooks/crypto-deposit",
            post(r::deposits::crypto_deposit_webhook),
        )
        .route(
            "/webhooks/bank-payout",
            post(r::payouts::bank_payout_webhook),
        )
        // Dev helper
        .route("/dev/simulate-deposit", post(r::deposits::simulate_deposit));

    Router::new()
        .route("/health", get(r::health::health))
        .route("/ready", get(r::health::ready))
        .nest("/api/v1", v1)
        .with_state(state)
        .layer(
            ServiceBuilder::new()
                .layer(SetRequestIdLayer::new(
                    x_request_id.clone(),
                    MakeRequestUuid,
                ))
                .layer(PropagateRequestIdLayer::new(x_request_id))
                .layer(TraceLayer::new_for_http())
                .layer(CorsLayer::permissive()),
        )
}
