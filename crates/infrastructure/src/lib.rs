use reqwest::{Client, Method, Response, StatusCode};
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

#[derive(Clone)]
pub struct Supabase {
    client: Client,
    url: String,
    key: String,
}

#[derive(Deserialize)]
pub struct Identity {
    #[serde(alias = "sub")]
    pub id: Uuid,
}

impl Supabase {
    pub fn from_env(default_url: Option<&str>) -> Option<Self> {
        let url = std::env::var("SUPABASE_URL")
            .ok()
            .filter(|url| !url.is_empty())
            .or_else(|| default_url.map(str::to_owned))?;
        let key = std::env::var("SUPABASE_SECRET_KEY").ok()?;
        if key.is_empty() {
            return None;
        }
        Some(Self::new(url, key))
    }

    pub fn new(url: String, key: String) -> Self {
        Self {
            client: Client::builder()
                .timeout(std::time::Duration::from_secs(10))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .expect("HTTP client configuration"),
            url: url.trim_end_matches('/').to_owned(),
            key,
        }
    }

    pub fn auth_issuer(&self) -> String {
        format!("{}/auth/v1", self.url)
    }

    pub async fn oauth_identity(&self, token: &str) -> reqwest::Result<Identity> {
        self.auth_identity("oauth/userinfo", token)
            .await?
            .error_for_status()?
            .json()
            .await
    }

    pub async fn identity(&self, token: &str) -> reqwest::Result<Identity> {
        let user = self.auth_identity("user", token).await?;
        // Supabase can forbid OAuth tokens on /user; UserInfo verifies the same
        // bearer token and its active session without granting Auth account access.
        let response = if user.status() == StatusCode::FORBIDDEN {
            self.auth_identity("oauth/userinfo", token).await?
        } else {
            user
        };
        response.error_for_status()?.json().await
    }

    async fn auth_identity(&self, path: &str, token: &str) -> reqwest::Result<Response> {
        self.client
            .get(format!("{}/auth/v1/{path}", self.url))
            .header("apikey", &self.key)
            .bearer_auth(token)
            .send()
            .await
    }

    async fn storage(
        &self,
        method: Method,
        path: &str,
        input: Option<Value>,
    ) -> reqwest::Result<Response> {
        let mut request = self
            .client
            .request(method, format!("{}/storage/v1/{path}", self.url))
            .header("apikey", &self.key);
        // Legacy service-role keys are JWTs; new secret keys use apikey only.
        if !self.key.starts_with("sb_secret_") {
            request = request.bearer_auth(&self.key);
        }
        if let Some(input) = input {
            request = request.json(&input);
        }
        request.send().await?.error_for_status()
    }

    pub async fn upload_url(&self, key: Uuid) -> reqwest::Result<String> {
        #[derive(Deserialize)]
        struct SignedUpload {
            url: String,
        }
        let body: SignedUpload = self
            .storage(
                Method::POST,
                &format!("object/upload/sign/exam-commons/{key}"),
                Some(serde_json::json!({})),
            )
            .await?
            .json()
            .await?;
        Ok(format!("{}/storage/v1{}", self.url, body.url))
    }

    pub async fn download_url(&self, key: Uuid) -> reqwest::Result<String> {
        #[derive(Deserialize)]
        struct SignedDownload {
            #[serde(rename = "signedURL")]
            url: String,
        }
        let body: SignedDownload = self
            .storage(
                Method::POST,
                &format!("object/sign/exam-commons/{key}"),
                Some(serde_json::json!({"expiresIn": 60})),
            )
            .await?
            .json()
            .await?;
        Ok(format!("{}/storage/v1{}", self.url, body.url))
    }
}
