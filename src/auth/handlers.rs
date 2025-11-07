// src/auth/handlers.rs
// Authentication HTTP handlers

use axum::{
    extract::{Extension, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{state::AppState, db};
use super::{jwt::{generate_token, Claims}, password::{hash_password, verify_password}};

#[derive(Debug, Deserialize)]
pub struct RegisterRequest {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Serialize)]
pub struct AuthResponse {
    pub token: String,
    pub username: String,
    pub bank_user_id: String,
}

pub async fn register_handler(
    State(state): State<AppState>,
    Json(payload): Json<RegisterRequest>,
) -> impl IntoResponse {
    if payload.password.len() < 3 {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Password must be at least 3 characters" }))
        ));
    }

    let password_hash = hash_password(&payload.password)
        .map_err(|_| (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "Failed to hash password" }))
        ))?;

    // Generate bank_user_id based on username (you can make this more sophisticated)
    let bank_user_id = format!("team275-{}", payload.username);

    let user = db::users::create_user(&state.db_pool, &payload.username, &password_hash, &bank_user_id)
        .await
        .map_err(|e| (
            StatusCode::CONFLICT,
            Json(json!({ "error": format!("Username already exists or database error: {}", e) }))
        ))?;

    let token = generate_token(user.id, &user.username, &user.bank_user_id)
        .map_err(|_| (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "Failed to generate token" }))
        ))?;

    Ok::<_, (StatusCode, Json<serde_json::Value>)>((
        StatusCode::CREATED,
        Json(AuthResponse {
            token,
            username: user.username,
            bank_user_id: user.bank_user_id,
        })
    ))
}

pub async fn login_handler(
    State(state): State<AppState>,
    Json(payload): Json<LoginRequest>,
) -> impl IntoResponse {
    let user_data = db::users::get_user_by_username(&state.db_pool, &payload.username)
        .await
        .map_err(|_| (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "Database error" }))
        ))?
        .ok_or_else(|| (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "Invalid username or password" }))
        ))?;

    let (user_id, password_hash, bank_user_id) = user_data;

    let is_valid = verify_password(&payload.password, &password_hash)
        .map_err(|_| (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "Password verification failed" }))
        ))?;

    if !is_valid {
        return Err((
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "Invalid username or password" }))
        ));
    }

    let token = generate_token(user_id, &payload.username, &bank_user_id)
        .map_err(|_| (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "Failed to generate token" }))
        ))?;

    Ok::<_, (StatusCode, Json<serde_json::Value>)>((
        StatusCode::OK,
        Json(AuthResponse {
            token,
            username: payload.username,
            bank_user_id,
        })
    ))
}

pub async fn me_handler(
    Extension(claims): Extension<Claims>,
) -> impl IntoResponse {
    (
        StatusCode::OK,
        Json(json!({
            "user_id": claims.sub,
            "username": claims.username,
            "bank_user_id": claims.bank_user_id,
        }))
    )
}
