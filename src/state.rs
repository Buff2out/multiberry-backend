// src/state.rs

use crate::db;
use crate::api::BankingClients;
use sqlx::PgPool;
use std::env;

/// Global application state, accessible in all handlers
#[derive(Clone)]
pub struct AppState {
    pub db_pool: PgPool,
    pub banking_clients: BankingClients,
    pub bank_team_id: String,  // e.g., "team275" from VBANK_CLIENT_ID env var
}

impl AppState {
    pub async fn new() -> Self {
        let db_pool = db::init_pool().await;
        println!("✅ Database connection pool created successfully.");
        
        let banking_clients = BankingClients::new()
            .await
            .expect("Failed to initialize banking clients");
        println!("✅ Banking API clients initialized.");

        let bank_team_id = env::var("VBANK_CLIENT_ID")
            .expect("VBANK_CLIENT_ID environment variable must be set");

        Self {
            db_pool,
            banking_clients,
            bank_team_id,
        }
    }
}
