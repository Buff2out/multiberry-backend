// src/db/accounts.rs

use sqlx::PgPool;
use chrono::{DateTime, Utc, NaiveDate};

pub async fn store_account(
    pool: &PgPool,
    account_id: &str,
    user_id: &str,        // team275-6
    bank_code: &str,      // vbank
    status: &str,
    currency: &str,
    account_type: &str,
    account_sub_type: Option<&str>,
    nickname: &str,
    description: Option<&str>,
    opening_date: Option<NaiveDate>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO accounts 
            (account_id, user_id, bank_code, status, currency, account_type, 
             account_sub_type, nickname, description, opening_date)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
        ON CONFLICT (account_id, bank_code)
        DO UPDATE SET updated_at = NOW()
        "#,
        account_id,
        user_id,
        bank_code,
        status,
        currency,
        account_type,
        account_sub_type,
        nickname,
        description,
        opening_date
    )
    .execute(pool)
    .await?;
    
    Ok(())
}

pub async fn get_accounts_for_user(
    pool: &PgPool,
    user_id: &str,
    bank_code: &str,
) -> Result<Vec<(String, String)>, sqlx::Error> {  // Returns (account_id, nickname)
    sqlx::query!(
        r#"
        SELECT account_id, nickname
        FROM accounts
        WHERE user_id = $1 AND bank_code = $2
        "#,
        user_id,
        bank_code
    )
    .fetch_all(pool)
    .await
    .map(|rows| rows.into_iter().map(|r| (r.account_id, r.nickname)).collect())
}
