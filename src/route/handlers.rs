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
    AppState,
    api::{client::Bank, BankingError},
    db,
};

use crate::auth::jwt::Claims;
use tracing::info;
use axum::Extension;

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
    Path(bank_code): Path<String>,  // ← Only bank_code now
    Extension(claims): Extension<Claims>,  // ← Get user_id from JWT!
) -> impl IntoResponse {
    let user_id = &claims.bank_user_id;  // ← Extract from JWT
    
    let bank = bank_code.parse::<Bank>()
        .map_err(|_| (StatusCode::BAD_REQUEST, Json(json!({
            "error": "Invalid bank code. Use: vbank, abank, or sbank"
        }))))?;

    // Rest stays the same - just use `user_id` variable
    let client = state.banking_clients.get_client(bank);
    
    let consent_response = client
        .request_consent(user_id)  // ← Use extracted user_id
        .await
        .map_err(map_banking_error)?;

    let expires_at = chrono::DateTime::parse_from_rfc3339(&consent_response.created_at)
        .ok()
        .map(|dt| dt.with_timezone(&chrono::Utc))
        .unwrap_or_else(|| chrono::Utc::now())
        + chrono::Duration::days(365);

    db::consents::store_consent(
        &state.db_pool,
        user_id,  // ← Use extracted user_id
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
    Path(bank_code): Path<String>,  // ← Only bank_code now
    Extension(claims): Extension<Claims>,  // ← Get user_id from JWT!
) -> impl IntoResponse {
    let user_id = &claims.bank_user_id;  // ← Extract from JWT
    
    let bank = bank_code.parse::<Bank>()
        .map_err(|_| (StatusCode::BAD_REQUEST, Json(json!({
            "error": "Invalid bank code"
        }))))?;

    db::consents::get_valid_consent(&state.db_pool, user_id, bank.code())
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
    Path(bank_code): Path<String>,  // ← Only bank_code now
    Extension(claims): Extension<Claims>,  // ← Get user_id from JWT!
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = &claims.bank_user_id;  // ← Extract from JWT
    
    let bank = bank_code.parse::<Bank>()
        .map_err(|_| (StatusCode::BAD_REQUEST, Json(json!({ "error": "Invalid bank code" }))))?;

    let consent_id = db::consents::get_valid_consent(&state.db_pool, user_id, bank.code())
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?
        .ok_or_else(|| (
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "No valid consent. Please request consent first." }))
        ))?;

    let client = state.banking_clients.get_client(bank);
    
    let accounts_response = client.get_accounts(user_id, &consent_id)
        .await
        .map_err(map_banking_error)?;

    // ✨ Save accounts to database
    for account in &accounts_response.data.account {
        let _ = db::accounts::store_account(
            &state.db_pool,
            &account.account_id,
            user_id,  // ← Use extracted user_id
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
    Path((bank_code, account_id)): Path<(String, String)>,  // ← Changed: no user_id
    Query(params): Query<TransactionQuery>,
    Extension(claims): Extension<Claims>,  // ← Get user_id from JWT!
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = &claims.bank_user_id;  // ← Extract from JWT
    
    let bank = bank_code.parse::<Bank>()
        .map_err(|_| (StatusCode::BAD_REQUEST, Json(json!({ "error": "Invalid bank code" }))))?;

    let consent_id = db::consents::get_valid_consent(&state.db_pool, user_id, bank.code())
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

    // ✨ Save all transactions to cache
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
            tx.booking_date_time,
            tx.value_date_time,
            &tx.transaction_information,
            tx.bank_transaction_code.as_ref().map(|b| b.code.as_str()),
        ).await;
    }

    Ok(Json(serde_json::to_value(transactions_response).unwrap()))
}

pub async fn get_all_transactions_handler(
    State(state): State<AppState>,
    Query(params): Query<TransactionQuery>,
    Extension(claims): Extension<Claims>,  // ← Add this
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let bank_user_id = &claims.bank_user_id;
    let page = params.page.unwrap_or(1);
    let limit = params.limit.unwrap_or(20);  // Default: 20 на странице для ленты
    
    info!("📊 Fetching ALL transactions page {} (limit {})", page, limit);
    
    // Validate
    if limit > 100 {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "limit max 100" }))
        ));
    }
    
    let offset = (page - 1) * limit;

    // Get total count
    let total_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM transactions WHERE account_id IN (
            SELECT account_id FROM accounts WHERE user_id = $1
        )"
    )
    .bind(&bank_user_id)
    .fetch_one(&state.db_pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?;

    // Get paginated transactions
    let transactions = sqlx::query!(
        r#"
        SELECT 
          transaction_id,
          account_id,
          bank_code,
          amount,
          currency,
          credit_debit_indicator,
          transaction_information,
          booking_date_time
        FROM transactions
        WHERE account_id IN (
          SELECT account_id FROM accounts WHERE user_id = $1
        )
        ORDER BY booking_date_time DESC
        LIMIT $2 OFFSET $3
        "#,
        bank_user_id,
        limit as i64,
        offset as i64
    )
    .fetch_all(&state.db_pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?;

    let total_pages = (total_count as f64 / limit as f64).ceil() as u32;

    Ok(Json(json!({
        "data": {
            "transactions": transactions.into_iter().map(|tx| json!({
                "transaction_id": tx.transaction_id,
                "account_id": tx.account_id,
                "bank_code": tx.bank_code,
                "amount": tx.amount,
                "currency": tx.currency,
                "credit_debit_indicator": tx.credit_debit_indicator,
                "transaction_information": tx.transaction_information,
                "booking_date_time": tx.booking_date_time,
            })).collect::<Vec<_>>()
        },
        "meta": {
            "current_page": page,
            "page_size": limit,
            "total_pages": total_pages,
            "total_records": total_count,
            "has_next": page < total_pages,
            "has_prev": page > 1,
        }
    })))
}



pub async fn delete_consent_handler(
    State(state): State<AppState>,
    Path(bank_code): Path<String>,  // ← Only bank_code now
    Extension(claims): Extension<Claims>,  // ← Get user_id from JWT!
) -> impl IntoResponse {
    let user_id = &claims.bank_user_id;  // ← Extract from JWT
    
    let bank = bank_code.parse::<Bank>()
        .map_err(|_| (StatusCode::BAD_REQUEST, Json(json!({ "error": "Invalid bank code" }))))?;

    let consent_id = db::consents::get_valid_consent(&state.db_pool, user_id, bank.code())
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
