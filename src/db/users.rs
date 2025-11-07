// src/db/users.rs

use sqlx::PgPool;

#[derive(Debug, Clone)]
pub struct User {
    pub id: i32,
    pub username: String,
    pub bank_user_id: String,  // Keep this - it's team275-X
}

pub async fn create_user(
    pool: &PgPool,
    username: &str,
    password_hash: &str,
    bank_user_id: &str,
) -> Result<User, sqlx::Error> {
    sqlx::query_as!(
        User,
        r#"
        INSERT INTO users (username, password_hash, bank_user_id)
        VALUES ($1, $2, $3)
        RETURNING id, username, bank_user_id
        "#,
        username,
        password_hash,
        bank_user_id
    )
    .fetch_one(pool)
    .await
}

pub async fn get_user_by_username(
    pool: &PgPool,
    username: &str,
) -> Result<Option<(i32, String, String)>, sqlx::Error> {
    sqlx::query!(
        r#"
        SELECT id, password_hash, bank_user_id
        FROM users
        WHERE username = $1
        "#,
        username
    )
    .fetch_optional(pool)
    .await
    .map(|row| row.map(|r| (r.id, r.password_hash, r.bank_user_id)))
}

pub async fn get_user_by_id(
    pool: &PgPool,
    user_id: i32,
) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as!(
        User,
        r#"
        SELECT id, username, bank_user_id
        FROM users
        WHERE id = $1
        "#,
        user_id
    )
    .fetch_optional(pool)
    .await
}
