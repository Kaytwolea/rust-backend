use axum::{
    extract::{FromRequest, FromRequestParts, Query, Request},
    Json,
};
use serde::de::DeserializeOwned;

use crate::{api::validation::message_from_serde, error::AppError, AppState};

/// JSON extractor that converts Axum rejections into the global 422 envelope.
pub struct ApiJson<T>(pub T);

impl<T> FromRequest<AppState> for ApiJson<T>
where
    T: DeserializeOwned,
{
    type Rejection = AppError;

    async fn from_request(req: Request, state: &AppState) -> Result<Self, Self::Rejection> {
        match Json::<T>::from_request(req, state).await {
            Ok(Json(value)) => Ok(Self(value)),
            Err(rejection) => Err(AppError::FieldValidation(message_from_serde(
                &rejection.body_text(),
            ))),
        }
    }
}

/// Query extractor that converts Axum rejections into the global 422 envelope.
pub struct ApiQuery<T>(pub T);

impl<T> FromRequestParts<AppState> for ApiQuery<T>
where
    T: DeserializeOwned,
{
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        match Query::<T>::from_request_parts(parts, state).await {
            Ok(Query(value)) => Ok(Self(value)),
            Err(rejection) => Err(AppError::FieldValidation(rejection.body_text())),
        }
    }
}
