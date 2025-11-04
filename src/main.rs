// Подключаем модули напрямую без mod.rs!
mod banking {
    pub mod client;
    pub mod models;
    pub mod error;
}

mod services {
    pub mod account_service;
    pub mod consent_service;
}

mod handlers {
    pub mod health;
    pub mod accounts;
}

mod config;
mod db;
mod error;

use axum::{
    routing::get,
    Router,
};
use std::net::SocketAddr;

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();

    let db_pool = db::init_pool().await;
    
    let banking_clients = banking::client::init_all_banks().await;

    let app_state = AppState {
        db_pool,
        banking_clients,
    };

    let app = Router::new()
        .route("/api/health", get(handlers::health::health_handler))
        .route("/api/accounts/aggregated", get(handlers::accounts::get_aggregated_accounts))
        .with_state(app_state);

    let addr = SocketAddr::from(([0, 0, 0, 0], 3000));
    println!("🚀 Server listening on {}", addr);
    
    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

#[derive(Clone)]
pub struct AppState {
    pub db_pool: sqlx::PgPool,
    pub banking_clients: BankingClients,
}

#[derive(Clone)]
pub struct BankingClients {
    pub vbank: banking::client::BankClient,
    pub abank: banking::client::BankClient,
    pub sbank: banking::client::BankClient,
}
