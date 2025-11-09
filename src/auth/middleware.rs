// src/auth/middleware.rs

use axum::{
    body::Body,
    extract::Request,
    http::{HeaderMap, StatusCode},
    middleware::Next,
    response::Response,
    Json,
};
use tracing::{info, error};
use serde_json::json;

use super::jwt::validate_token;

pub async fn auth_middleware(
    headers: HeaderMap,
    mut req: Request<Body>,
    next: Next,
) -> Result<Response, (StatusCode, Json<serde_json::Value>)> {
    let token = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "Missing or invalid authorization header" }))
        ))?;

    let claims = validate_token(token).map_err(|_| (
        StatusCode::UNAUTHORIZED,
        Json(json!({ "error": "Invalid or expired token" }))
    ))?;
    info!("🔑auth_middleware token: {}", token);

    req.extensions_mut().insert(claims);
    
    Ok(next.run(req).await)
}
