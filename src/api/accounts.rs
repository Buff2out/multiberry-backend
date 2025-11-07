// src/api/accounts.rs
// Account data retrieval

use super::{client::{BankClient, BankingError}, models::{ApiResponse, AccountData, TransactionData}};

impl BankClient {
    pub async fn get_accounts(
        &self,
        client_id: &str,
        consent_id: &str,
    ) -> Result<ApiResponse<AccountData>, BankingError> {
        let token = self.get_token().await?;

        let response = self.http_client
            .get(self.base_url.join("/accounts")?)
            .bearer_auth(token)
            .header("x-consent-id", consent_id)
            .header("x-requesting-bank", self.client_id.as_str())
            .query(&[("client_id", client_id)])
            .send()
            .await?;

        match response.status().is_success() {
            true => response.json().await.map_err(Into::into),
            false => Err(BankingError::ApiError {
                status: response.status().as_u16(),
                body: response.text().await.unwrap_or_default(),
            }),
        }
    }

}
