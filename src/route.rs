// src/route.rs

pub mod handlers;

use axum::{routing::{get, post}, Router};
use crate::state::AppState;

pub fn router(app_state: AppState) -> Router {
    Router::new()
        // Health check
        .route("/api/health", get(handlers::health_handler))
        
        // Consent management
        .route("/api/consent/:bank/:user_id", 
            post(handlers::create_consent_handler)
            .get(handlers::get_consent_handler)
        )
        
        // Account access
        .route("/api/accounts/:bank/:user_id", 
            get(handlers::get_accounts_handler)
        )
        
        // Transaction access
        .route("/api/transactions/:bank/:user_id/:account_id", 
            get(handlers::get_transactions_handler)
        )
        
        .with_state(app_state)
}
