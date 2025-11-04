// src/main.rs
mod route;  // Объявляем модуль route (это либо route.rs, либо route/mod.rs)
mod db;     // Объявляем модуль для работы с БД

use std::net::SocketAddr;
use sqlx::PgPool;

/// Общее состояние приложения, передаётся во все handlers
/// Это паттерн Axum: State<AppState> используется в extract'ах
#[derive(Clone)]
pub struct AppState {
    pub db_pool: PgPool,
}

#[tokio::main]
async fn main() {
    // 1. Загружаем переменные окружения из .env или secrets (через sops)
    dotenvy::dotenv().ok();

    // 2. Инициализируем базу данных
    let db_pool = db::init_pool().await;
    println!("✅ Database connection pool created successfully.");

    // 3. Создаём общее состояние приложения
    let app_state = AppState { db_pool };

    // 4. Конфигурируем роуты (все роуты централизованы в route::router())
    let app = route::router(app_state);

    // 5. Запускаем сервер
    let addr = SocketAddr::from(([0, 0, 0, 0], 3000));
    println!("🚀 Server listening on {}", addr);

    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}
