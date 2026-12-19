//! RSA signing for V4 URLs: a local service-account key, or keyless IAM `signBlob`.

use std::sync::Arc;

use async_trait::async_trait;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine as _;
use rsa::pkcs1::DecodeRsaPrivateKey;
use rsa::pkcs1v15::SigningKey;
use rsa::pkcs8::DecodePrivateKey;
use rsa::signature::{SignatureEncoding, Signer as _};
use rsa::{RsaPrivateKey, RsaPublicKey};
use sha2::Sha256;

use crate::auth::AccessTokenSource;
use crate::error::{GcsError, Result};

/// How a V4 signed URL gets its `GOOG4-RSA-SHA256` signature.
///
/// The signer owns the client email because V4 covers it in `X-Goog-Credential`.
#[async_trait]
pub trait UrlSigner: Send + Sync + 'static {
    /// The service account email that signs, as it appears in `X-Goog-Credential`.
    fn client_email(&self) -> &str;

    /// Signs the V4 string-to-sign with RSA PKCS#1 v1.5 over SHA-256 and returns the raw
    /// signature bytes (not hex, not base64).
    async fn sign_string_to_sign(&self, string_to_sign: &[u8]) -> Result<Vec<u8>>;
}

/// Signs with a service-account RSA private key held in the process.
///
/// This is the mode for a service-account JSON key file (`client_email` + `private_key`), and it
/// needs no network and no GCP SDK. It does **not** work for Workload Identity Federation or
/// impersonation, where no private key exists; use [`IamSignBlobSigner`] there.
pub struct ServiceAccountRsaSigner {
    email: String,
    key: Arc<RsaPrivateKey>,
}

impl std::fmt::Debug for ServiceAccountRsaSigner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServiceAccountRsaSigner")
            .field("email", &self.email)
            .finish_non_exhaustive()
    }
}

impl ServiceAccountRsaSigner {
    /// Builds a signer from a PEM private key, accepting PKCS#8 (`-----BEGIN PRIVATE KEY-----`)
    /// and PKCS#1 (`-----BEGIN RSA PRIVATE KEY-----`).
    ///
    /// # Errors
    ///
    /// Fails when the key can't be parsed.
    pub fn from_pem(email: impl Into<String>, pem: &str) -> Result<Self> {
        let key = RsaPrivateKey::from_pkcs8_pem(pem)
            .or_else(|_| RsaPrivateKey::from_pkcs1_pem(pem))
            .map_err(|error| {
                GcsError::Config(format!("the service account private key isn't usable: {error}"))
            })?;
        Ok(Self { email: email.into(), key: Arc::new(key) })
    }

    /// Builds a signer from an already-parsed key.
    pub fn from_key(email: impl Into<String>, key: RsaPrivateKey) -> Self {
        Self { email: email.into(), key: Arc::new(key) }
    }

    /// The matching public key, for verifying signatures in tests.
    #[must_use]
    pub fn public_key(&self) -> RsaPublicKey {
        RsaPublicKey::from(&*self.key)
    }
}

#[async_trait]
impl UrlSigner for ServiceAccountRsaSigner {
    fn client_email(&self) -> &str {
        &self.email
    }

    async fn sign_string_to_sign(&self, string_to_sign: &[u8]) -> Result<Vec<u8>> {
        // PKCS#1 v1.5 signing is deterministic, which is what the conformance tests rely on.
        let signing_key = SigningKey::<Sha256>::new((*self.key).clone());
        Ok(signing_key.sign(string_to_sign).to_vec())
    }
}

/// One `signBlob` call, as a transport has to send it.
#[derive(Debug, Clone)]
pub struct SignBlobRequest {
    /// The full IAM endpoint, such as
    /// `https://iamcredentials.googleapis.com/v1/projects/-/serviceAccounts/sa@project.iam.gserviceaccount.com:signBlob`.
    pub url: String,
    /// The OAuth bearer token for the IAM API.
    pub bearer_token: String,
    /// The base64-encoded bytes to sign.
    pub payload_base64: String,
}

/// Sends `signBlob` calls. Implemented by [`ReqwestSignBlobTransport`], and by test doubles.
#[async_trait]
pub trait SignBlobTransport: Send + Sync + 'static {
    /// Performs the call and returns the base64 `signedBlob` from the response.
    async fn sign_blob(&self, request: SignBlobRequest) -> Result<String>;
}

/// The real `signBlob` transport. It POSTs to the full URL in [`SignBlobRequest::url`].
pub struct ReqwestSignBlobTransport {
    client: reqwest::Client,
}

impl std::fmt::Debug for ReqwestSignBlobTransport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReqwestSignBlobTransport").finish_non_exhaustive()
    }
}

impl Default for ReqwestSignBlobTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl ReqwestSignBlobTransport {
    /// Builds the transport with a fresh HTTP client.
    #[must_use]
    pub fn new() -> Self {
        Self { client: reqwest::Client::new() }
    }
}

#[async_trait]
impl SignBlobTransport for ReqwestSignBlobTransport {
    async fn sign_blob(&self, request: SignBlobRequest) -> Result<String> {
        let response = self
            .client
            .post(&request.url)
            .bearer_auth(&request.bearer_token)
            .json(&serde_json::json!({ "payload": request.payload_base64 }))
            .send()
            .await
            .map_err(|error| GcsError::Signing(format!("the signBlob call failed: {error}")))?;

        let status = response.status();
        let body = response
            .text()
            .await
            .map_err(|error| GcsError::Signing(format!("the signBlob body failed: {error}")))?;

        if !status.is_success() {
            return Err(GcsError::Http {
                status: status.as_u16(),
                message: body.chars().take(512).collect(),
            });
        }

        signed_blob_from_json(&body)
    }
}

fn signed_blob_from_json(body: &str) -> Result<String> {
    let value: serde_json::Value = serde_json::from_str(body)
        .map_err(|error| GcsError::Signing(format!("the signBlob response isn't JSON: {error}")))?;
    value
        .get("signedBlob")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| GcsError::Signing("the signBlob response has no signedBlob".into()))
}

/// Signs through the IAM Credentials API, so no private key is needed at rest.
///
/// This is the Workload Identity Federation / GKE / Cloud Run path: the workload holds no key,
/// only an access token, and IAM signs on the service account's behalf.
///
/// The transport is a trait object so tests can exercise the request and response shape without
/// a live GCP project.
pub struct IamSignBlobSigner {
    email: String,
    base_url: String,
    credentials: Arc<dyn AccessTokenSource>,
    transport: Arc<dyn SignBlobTransport>,
}

/// The public IAM Credentials API base.
const DEFAULT_IAM_BASE_URL: &str = "https://iamcredentials.googleapis.com";

impl std::fmt::Debug for IamSignBlobSigner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IamSignBlobSigner")
            .field("email", &self.email)
            .finish_non_exhaustive()
    }
}

impl IamSignBlobSigner {
    /// Builds a signer for `email`, using `credentials` for the IAM call.
    pub fn new(email: impl Into<String>, credentials: Arc<dyn AccessTokenSource>) -> Self {
        Self {
            email: email.into(),
            base_url: DEFAULT_IAM_BASE_URL.to_owned(),
            credentials,
            transport: Arc::new(ReqwestSignBlobTransport::new()),
        }
    }

    /// Points the signer at another IAM API base, such as a test double or a private endpoint.
    #[must_use]
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into().trim_end_matches('/').to_owned();
        self
    }

    /// Replaces the transport, for tests or for a private IAM endpoint.
    #[must_use]
    pub fn with_transport(mut self, transport: Arc<dyn SignBlobTransport>) -> Self {
        self.transport = transport;
        self
    }

    /// The IAM endpoint this signer calls.
    #[must_use]
    pub fn sign_blob_url(&self) -> String {
        sign_blob_url(&self.base_url, &self.email)
    }
}

/// Builds the `signBlob` URL for a service account, where `-` is the project wildcard.
#[must_use]
pub fn sign_blob_url(base_url: &str, email: &str) -> String {
    format!(
        "{}/v1/projects/-/serviceAccounts/{}:signBlob",
        base_url.trim_end_matches('/'),
        email
    )
}

#[async_trait]
impl UrlSigner for IamSignBlobSigner {
    fn client_email(&self) -> &str {
        &self.email
    }

    async fn sign_string_to_sign(&self, string_to_sign: &[u8]) -> Result<Vec<u8>> {
        let token = self.credentials.access_token().await?;
        let url = self.sign_blob_url();
        let signed_blob = self
            .transport
            .sign_blob(SignBlobRequest {
                url,
                bearer_token: token,
                payload_base64: BASE64.encode(string_to_sign),
            })
            .await?;
        BASE64
            .decode(signed_blob.as_bytes())
            .map_err(|error| GcsError::Signing(format!("signedBlob isn't base64: {error}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::StaticToken;

    #[test]
    fn signer_base_url_drives_the_sign_blob_endpoint() {
        let signer = IamSignBlobSigner::new(
            "sa@p.iam.gserviceaccount.com",
            Arc::new(StaticToken::new("token")),
        )
        .with_base_url("https://iam.test/");
        assert_eq!(
            signer.sign_blob_url(),
            "https://iam.test/v1/projects/-/serviceAccounts/sa@p.iam.gserviceaccount.com:signBlob"
        );
    }

    #[test]
    fn sign_blob_url_is_the_iam_resource() {
        assert_eq!(
            sign_blob_url(
                "https://iamcredentials.googleapis.com/",
                "sa@p.iam.gserviceaccount.com"
            ),
            "https://iamcredentials.googleapis.com/v1/projects/-/serviceAccounts/sa@p.iam.gserviceaccount.com:signBlob"
        );
    }

    #[test]
    fn missing_signed_blob_is_an_error() {
        let error = signed_blob_from_json("{}").unwrap_err();
        assert!(error.to_string().contains("signedBlob"));
    }
}
