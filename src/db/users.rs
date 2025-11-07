// src/db/users.rs

use sqlx::PgPool;

#[derive(Debug, Clone)]
pub struct User {
    pub id: i32,
    pub bank_user_id: String,
}

pub async fn create_user(
    pool: &PgPool,
    bank_user_id: &str,
    password_hash: &str,
) -> Result<User, sqlx::Error> {
    sqlx::query_as!(
        User,
        r#"
        INSERT INTO users (bank_user_id, password_hash)
        VALUES ($1, $2)
        RETURNING id, bank_user_id
        "#,
        bank_user_id,
        password_hash
    )
    .fetch_one(pool)
    .await
}

pub async fn get_user_by_bank_user_id(
    pool: &PgPool,
    bank_user_id: &str,
) -> Result<Option<(i32, String)>, sqlx::Error> {
    sqlx::query!(
        r#"
        SELECT id, password_hash
        FROM users
        WHERE bank_user_id = $1
        "#,
        bank_user_id
    )
    .fetch_optional(pool)
    .await
    .map(|row| row.map(|r| (r.id, r.password_hash)))
}

pub async fn get_user_by_id(
    pool: &PgPool,
    user_id: i32,
) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as!(
        User,
        r#"
        SELECT id, bank_user_id
        FROM users
        WHERE id = $1
        "#,
        user_id
    )
    .fetch_optional(pool)
    .await
}
