// src/route/handlers.rs
// HTTP request handlers for the banking API

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use crate::{
    state::AppState,
    api::{client::Bank, BankingError},
    db,
};

use tracing::info;

// --- Health Check ---

pub async fn health_handler(
    State(state): State<AppState>,
) -> impl IntoResponse {
    sqlx::query("SELECT 1")
        .execute(&state.db_pool)
        .await
        .map(|_| (
            StatusCode::OK,
            Json(json!({ "status": "healthy", "database": "connected" }))
        ))
        .unwrap_or_else(|e| (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "status": "unhealthy", "error": e.to_string() }))
        ))
        .into_response()
}

// --- Consent Management ---

#[derive(Debug, Serialize)]
struct ConsentCreatedResponse {
    consent_id: String,
    expires_at: String,
    status: String,
    message: String,
}

pub async fn create_consent_handler(
    State(state): State<AppState>,
    Path((bank_code, user_id)): Path<(String, String)>,
) -> impl IntoResponse {
    let bank = bank_code.parse::<Bank>()
        .map_err(|_| (StatusCode::BAD_REQUEST, Json(json!({
            "error": "Invalid bank code. Use: vbank, abank, or sbank"
        }))))?;

    let client = state.banking_clients.get_client(bank);
    
    let consent_response = client
        .request_consent(&user_id)
        .await
        .map_err(map_banking_error)?;

    let expires_at = chrono::DateTime::parse_from_rfc3339(&consent_response.created_at)
        .ok()
        .map(|dt| dt.with_timezone(&chrono::Utc))
        .unwrap_or_else(|| chrono::Utc::now()) // fallback to now if parse fails
        + chrono::Duration::days(365);

    db::consents::store_consent(
        &state.db_pool,
        &user_id,
        bank.code(),
        &consent_response.consent_id,
        expires_at,
    )
    .await
    .map_err(|e| (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({ "error": format!("Failed to store consent: {}", e) }))
    ))?;

    Ok::<_, (StatusCode, Json<serde_json::Value>)>((
        StatusCode::CREATED,
        Json(json!({
            "consent_id": consent_response.consent_id,
            "expires_at": expires_at,
            "status": consent_response.status,
            "message": consent_response.message,
        }))
    ))
}

pub async fn get_consent_handler(
    State(state): State<AppState>,
    Path((bank_code, user_id)): Path<(String, String)>,
) -> impl IntoResponse {
    let bank = bank_code.parse::<Bank>()
        .map_err(|_| (StatusCode::BAD_REQUEST, Json(json!({
            "error": "Invalid bank code"
        }))))?;

    db::consents::get_valid_consent(&state.db_pool, &user_id, bank.code())
        .await
        .map_err(|e| (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() }))
        ))?
        .map(|consent_id| (
            StatusCode::OK,
            Json(json!({ "consent_id": consent_id, "bank": bank_code, "user_id": user_id }))
        ))
        .ok_or_else(|| (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "No valid consent found for this user and bank" }))
        ))
}

// --- Account Management ---

pub async fn get_accounts_handler(
    State(state): State<AppState>,
    Path((bank_code, user_id)): Path<(String, String)>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let bank = bank_code.parse::<Bank>()
        .map_err(|_| (StatusCode::BAD_REQUEST, Json(json!({ "error": "Invalid bank code" }))))?;

    let consent_id = db::consents::get_valid_consent(&state.db_pool, &user_id, bank.code())
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?
        .ok_or_else(|| (
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "No valid consent. Please request consent first." }))
        ))?;

    let client = state.banking_clients.get_client(bank);
    
    let accounts_response = client.get_accounts(&user_id, &consent_id)
        .await
        .map_err(map_banking_error)?;

    // ✨ NEW: Save accounts to database
    for account in &accounts_response.data.account {
        let _ = db::accounts::store_account(
            &state.db_pool,
            &account.account_id,
            &user_id,
            bank.code(),
            account.status.as_deref().unwrap_or("unknown"),
            &account.currency,
            &account.account_type,
            account.account_sub_type.as_deref(),
            &account.nickname,
            account.description.as_deref(),
            account.opening_date,
        ).await;
    }

    Ok(Json(serde_json::to_value(accounts_response).unwrap()))
}


// --- Transaction Management ---

#[derive(Debug, Deserialize)]
pub struct TransactionQuery {
    page: Option<u32>,
    limit: Option<u32>,
}

pub async fn get_transactions_handler(
    State(state): State<AppState>,
    Path((bank_code, user_id, account_id)): Path<(String, String, String)>,
    Query(params): Query<TransactionQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let bank = bank_code.parse::<Bank>()
        .map_err(|_| (StatusCode::BAD_REQUEST, Json(json!({ "error": "Invalid bank code" }))))?;

    let consent_id = db::consents::get_valid_consent(&state.db_pool, &user_id, bank.code())
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?
        .ok_or_else(|| (
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "No valid consent" }))
        ))?;

    let client = state.banking_clients.get_client(bank);
    
    let transactions_response = client.get_transactions(&account_id, &consent_id, params.page, params.limit)
        .await
        .map_err(map_banking_error)?;

    // ✨ NEW: Save all transactions to cache
    for tx in &transactions_response.data.transaction {
        let _ = db::transactions::store_transaction(
            &state.db_pool,
            &tx.transaction_id,
            &tx.account_id,
            bank.code(),
            &tx.amount.amount,
            &tx.amount.currency,
            &tx.credit_debit_indicator,
            &tx.status,
            tx.booking_date_time,  // Already DateTime<Utc>
            tx.value_date_time,     // Already Option<DateTime<Utc>>
            &tx.transaction_information,
            tx.bank_transaction_code.as_ref().map(|b| b.code.as_str()),
        ).await;
    }

    Ok(Json(serde_json::to_value(transactions_response).unwrap()))
}



pub async fn delete_consent_handler(
    State(state): State<AppState>,
    Path((bank_code, user_id)): Path<(String, String)>,
) -> impl IntoResponse {
    let bank = bank_code.parse::<Bank>()
        .map_err(|_| (StatusCode::BAD_REQUEST, Json(json!({ "error": "Invalid bank code" }))))?;

    let consent_id = db::consents::get_valid_consent(&state.db_pool, &user_id, bank.code())
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?
        .ok_or_else(|| (StatusCode::NOT_FOUND, Json(json!({ "error": "Consent not found" }))))?;

    let client = state.banking_clients.get_client(bank);
    
    // Delete from bank first
    client.delete_consent(&consent_id)
        .await
        .map_err(map_banking_error)?;

    // Then delete from our DB
    db::consents::delete_consent(&state.db_pool, &consent_id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?;

    Ok::<_, (StatusCode, Json<serde_json::Value>)>((StatusCode::OK, Json(json!({ "status": "deleted" }))))
}

pub async fn get_balances_handler(
    State(state): State<AppState>,
    Path((bank_code, account_id)): Path<(String, String)>,  // ← account_id, not user_id!
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let bank = bank_code.parse::<Bank>()
        .map_err(|_| (StatusCode::BAD_REQUEST, Json(json!({ "error": "Invalid bank code" }))))?;

    // We need to get consent from the account's user
    // For now, just get the first valid consent for this bank
    let consent_id = db::consents::get_first_valid_consent(&state.db_pool, bank.code())
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?
        .ok_or_else(|| (StatusCode::FORBIDDEN, Json(json!({ "error": "No valid consent" }))))?;

    let client = state.banking_clients.get_client(bank);
    
    info!("📊 Fetching balances for account: {} from bank: {}", account_id, bank.code());
    
    let response = client.get_balances(&account_id, &consent_id).await.map_err(map_banking_error)?;

    // ✨ Cache balances
    for balance in &response.data.balance {
        let _ = db::balances::store_balance(
            &state.db_pool,
            &balance.account_id,
            &balance.balance_type,
            &balance.amount.amount,
            &balance.amount.currency,
            balance.date_time,
        ).await;
    }

    Ok(Json(serde_json::to_value(response).unwrap()))
}




// --- Error Mapping ---

fn map_banking_error(err: BankingError) -> (StatusCode, Json<serde_json::Value>) {
    match err {
        BankingError::ApiError { status, body } => (
            StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
            Json(json!({ "error": "Bank API error", "details": body }))
        ),
        BankingError::RequestFailed(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "error": "Failed to communicate with bank", "details": e.to_string() }))
        ),
        _ => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": err.to_string() }))
        ),
    }
}
