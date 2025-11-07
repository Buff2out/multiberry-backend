// src/main.rs
mod route;
mod db;
mod state;
mod api;
mod auth;

use std::net::SocketAddr;
use crate::state::AppState;


/// Общее состояние приложения, передаётся во все handlers
/// Это паттерн Axum: State<AppState> используется в extract'ах

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();

    // Initialize tracing
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::DEBUG)
        .init();

    tracing::info!("🚀 Starting Multiberry Backend Server");

    let app_state = AppState::new().await;
    let app = route::router(app_state);

    let addr = std::net::SocketAddr::from(([0, 0, 0, 0], 3000));
    println!("🚀 Server listening on {}", addr);

    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

