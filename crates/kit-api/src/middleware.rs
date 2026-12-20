//! Bearer API key authentication middleware and scope enforcement.

use std::collections::BTreeSet;
use std::fmt;
use std::sync::Arc;

use kit_core::controls::{ActorPermissionAuthorizer, Authorizer, ControlError};
use kit_core::tenancy::{
    ACCOUNT_ID_CONTEXT_KEY, AccountId, ActorContext, TENANT_CONTEXT_KEY, UserId,
};
use laravel::http::{Json, Middleware, Next, Request, Response, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::key::{ApiKeyEnvironment, ApiKeyId, parse_api_key};
use crate::rate_limit::{RateLimitRequest, apply_rate_limit_headers};
use crate::service::ApiKeyService;
use crate::ApiError;

/// Default bearer authentication realm.
pub const DEFAULT_REALM: &str = "api";
/// Default header carrying the requested account identifier.
pub const DEFAULT_ACCOUNT_HEADER: &str = "x-account-id";

/// Request extension populated by [`AuthenticateApiKey`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiKeyAuthContext {
    /// API key identifier.
    pub api_key_id: ApiKeyId,
    /// Owning account.
    pub account_id: AccountId,
    /// User that created the key.
    pub created_by_user_id: UserId,
    /// Visible key prefix (safe for display, never the secret).
    pub key_prefix: String,
    /// Environment scope.
    pub environment: ApiKeyEnvironment,
    /// Scopes declared on the key.
    pub scopes: BTreeSet<String>,
    /// Effective permissions (owner permissions intersected with key scopes).
    pub effective_permissions: BTreeSet<String>,
    /// Optional per-key rate limit override.
    pub rate_limit_per_minute: Option<u32>,
}

fn error_json(status: StatusCode, message: &str) -> Response {
    Response::new(Json(json!({ "error": message }))).with_status(status)
}

fn unauthorized_response(realm: &str) -> Response {
    let escaped_realm = realm.replace('\\', "\\\\").replace('"', "\\\"");
    let mut response = error_json(StatusCode::UNAUTHORIZED, "invalid api key");
    if let Ok(value) = format!("Bearer realm=\"{escaped_realm}\"").parse() {
        response.headers_mut().insert("www-authenticate", value);
    }
    response
}

fn parse_bearer_value(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    if bytes.len() <= 7 {
        return None;
    }
    let (scheme, token_bytes) = bytes.split_at(7);
    if !scheme.eq_ignore_ascii_case(b"bearer ") {
        return None;
    }
    if token_bytes
        .iter()
        .any(|byte| byte.is_ascii_whitespace() || byte.is_ascii_control())
    {
        return None;
    }
    let token = std::str::from_utf8(token_bytes).ok()?;
    // Reject malformed tokens before any lookup or account header handling.
    parse_api_key(token).ok()?;
    Some(token.to_owned())
}

fn extract_requested_account(request: &Request, header: &str) -> Result<Option<AccountId>, ()> {
    let mut values = request.headers().get_all(header).iter();
    let Some(first) = values.next() else {
        return Ok(None);
    };
    if values.next().is_some() {
        return Err(());
    }
    let raw = first.to_str().map_err(|_| ())?;
    AccountId::parse(raw.trim()).map(Some).map_err(|_| ())
}

fn extract_bearer_token(request: &Request) -> Option<String> {
    let mut values = request.headers().get_all("authorization").iter();
    let first = values.next()?;
    if values.next().is_some() {
        return None;
    }
    let raw = first.to_str().ok()?;
    parse_bearer_value(raw)
}

fn map_auth_error(error: &ApiError, realm: &str) -> Response {
    match error {
        ApiError::Unauthorized(_) => unauthorized_response(realm),
        ApiError::Forbidden(_) => error_json(StatusCode::FORBIDDEN, "forbidden"),
        ApiError::Validation(_) | ApiError::Parse(_) => {
            error_json(StatusCode::BAD_REQUEST, "invalid request")
        }
        ApiError::NotFound(_) => error_json(StatusCode::NOT_FOUND, "not found"),
        ApiError::Conflict(_) => error_json(StatusCode::CONFLICT, "conflict"),
        ApiError::RateLimited(_) => {
            error_json(StatusCode::TOO_MANY_REQUESTS, "rate limit exceeded")
        }
        ApiError::Crypto(_) | ApiError::Database(_) | ApiError::Internal(_) => {
            error_json(StatusCode::INTERNAL_SERVER_ERROR, "internal server error")
        }
    }
}

/// Middleware that authenticates `Authorization: Bearer <api key>`.
///
/// Only the API key is trusted: session cookies and any pre-existing
/// `ActorContext`/`TenantContext` extensions are ignored and overwritten with
/// strictly account-scoped API key contexts.
#[derive(Clone)]
pub struct AuthenticateApiKey {
    service: ApiKeyService,
    realm: String,
    account_header: String,
}

impl fmt::Debug for AuthenticateApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthenticateApiKey")
            .field("service", &self.service)
            .field("realm", &self.realm)
            .field("account_header", &self.account_header)
            .finish()
    }
}

impl AuthenticateApiKey {
    /// Build the middleware against the shared API key service.
    #[must_use]
    pub fn new(service: ApiKeyService) -> Self {
        Self {
            service,
            realm: DEFAULT_REALM.to_owned(),
            account_header: DEFAULT_ACCOUNT_HEADER.to_owned(),
        }
    }

    /// Override the `WWW-Authenticate` bearer realm.
    #[must_use]
    pub fn with_realm(mut self, realm: impl Into<String>) -> Self {
        self.realm = realm.into();
        self
    }

    /// Override the header carrying the requested account identifier.
    #[must_use]
    pub fn with_account_header(mut self, header: impl Into<String>) -> Self {
        self.account_header = header.into();
        self
    }

    /// The configured realm.
    #[must_use]
    pub fn realm(&self) -> &str {
        &self.realm
    }

    /// The configured account header name.
    #[must_use]
    pub fn account_header(&self) -> &str {
        &self.account_header
    }
}

impl Middleware for AuthenticateApiKey {
    async fn handle(&self, mut request: Request, next: Next) -> laravel::Result<Response> {
        let Some(token) = extract_bearer_token(&request) else {
            return Ok(unauthorized_response(&self.realm));
        };

        let requested_account = match extract_requested_account(&request, &self.account_header) {
            Ok(account) => account,
            Err(()) => {
                return Ok(error_json(
                    StatusCode::BAD_REQUEST,
                    "invalid account header",
                ));
            }
        };

        let authenticated = match self
            .service
            .authenticate_bearer_token(&token, requested_account)
            .await
        {
            Ok(authenticated) => authenticated,
            Err(error) => return Ok(map_auth_error(&error, &self.realm)),
        };

        let now_epoch_secs = u64::try_from(jiff::Timestamp::now().as_second()).unwrap_or(0);
        let decision = match self
            .service
            .rate_limiter()
            .check_and_consume(RateLimitRequest {
                account_id: authenticated.account_id,
                key_id: authenticated.api_key_id,
                key_limit_override: authenticated.rate_limit_per_minute,
                now_epoch_secs,
            })
            .await
        {
            Ok(decision) => decision,
            Err(_) => {
                return Ok(error_json(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal server error",
                ));
            }
        };

        if !decision.allowed {
            let retry_after = decision.retry_after_secs.unwrap_or(1);
            let response = Response::new(Json(json!({
                "error": "rate limit exceeded",
                "retryAfter": retry_after,
            })))
            .with_status(StatusCode::TOO_MANY_REQUESTS);
            return Ok(apply_rate_limit_headers(response, &decision));
        }

        let auth_context = ApiKeyAuthContext {
            api_key_id: authenticated.api_key_id,
            account_id: authenticated.account_id,
            created_by_user_id: authenticated.created_by_user_id,
            key_prefix: authenticated.key_prefix.clone(),
            environment: authenticated.environment,
            scopes: authenticated.scopes.clone(),
            effective_permissions: authenticated.effective_permissions.clone(),
            rate_limit_per_minute: authenticated.rate_limit_per_minute,
        };
        let tenant = authenticated.tenant;
        let actor = authenticated.actor;

        laravel::context::add(ACCOUNT_ID_CONTEXT_KEY, tenant.account_id.to_string());
        laravel::context::add(TENANT_CONTEXT_KEY, tenant.clone());
        request.extensions_mut().insert(auth_context);
        request.extensions_mut().insert(tenant);
        request.extensions_mut().insert(actor);

        let response = next.run(request).await;
        Ok(apply_rate_limit_headers(response, &decision))
    }
}

/// Middleware that requires a specific permission from the authenticated actor.
#[derive(Clone)]
pub struct RequireApiScope {
    permission: String,
    authorizer: Arc<dyn Authorizer>,
}

impl fmt::Debug for RequireApiScope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RequireApiScope")
            .field("permission", &self.permission)
            .finish_non_exhaustive()
    }
}

impl RequireApiScope {
    /// Build the middleware with the default [`ActorPermissionAuthorizer`].
    #[must_use]
    pub fn new(permission: impl Into<String>) -> Self {
        Self {
            permission: permission.into(),
            authorizer: Arc::new(ActorPermissionAuthorizer),
        }
    }

    /// Override the authorization backend.
    #[must_use]
    pub fn with_authorizer(mut self, authorizer: Arc<dyn Authorizer>) -> Self {
        self.authorizer = authorizer;
        self
    }

    /// The required permission.
    #[must_use]
    pub fn permission(&self) -> &str {
        &self.permission
    }
}

impl Middleware for RequireApiScope {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        if let Err(response) =
            require_api_permission(&request, self.authorizer.as_ref(), &self.permission).await
        {
            return Ok(response);
        }
        Ok(next.run(request).await)
    }
}

/// Require `permission` for the request's [`ActorContext`].
///
/// Missing or unauthenticated actor yields `401`, a forbidden decision yields
/// `403`, and a backend authorization failure yields `500` without leaking
/// internals.
///
/// # Errors
///
/// Returns the ready-to-send JSON error [`Response`] when the actor is missing,
/// unauthenticated, or not authorized.
pub async fn require_api_permission(
    request: &Request,
    authorizer: &dyn Authorizer,
    permission: &str,
) -> Result<(), Response> {
    let Some(actor) = request.extension::<ActorContext>() else {
        return Err(error_json(
            StatusCode::UNAUTHORIZED,
            "authentication required",
        ));
    };
    if !actor.is_authenticated() {
        return Err(error_json(
            StatusCode::UNAUTHORIZED,
            "authentication required",
        ));
    }
    match authorizer.authorize(actor, permission).await {
        Ok(()) => Ok(()),
        Err(ControlError::Forbidden(_)) => {
            Err(error_json(StatusCode::FORBIDDEN, "forbidden"))
        }
        Err(ControlError::Backend(_)) => Err(error_json(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal server error",
        )),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use async_trait::async_trait;
    use kit_core::i18n::LocaleContext;
    use kit_core::tenancy::{AccountKind, AccountRole};
    use laravel::Application;
    use kit_core::tenancy::TenantContext;
    use laravel::config::Env;
    use laravel::testing::MakesHttpRequests;
    use serde_json::Value;

    use super::*;
    use crate::key::generate_api_key;
    use crate::principal::{ResolvedPrincipal, StaticPrincipalResolver};
    use crate::rate_limit::{InMemoryRateLimiter, RateLimitConfig};
    use crate::service::{ApiConfig, ApiKeyAuthStore, StoredApiKey};

    #[derive(Debug, Default)]
    struct FakeAuthStore {
        keys: Mutex<Vec<StoredApiKey>>,
    }

    impl FakeAuthStore {
        fn with_key(self, key: StoredApiKey) -> Self {
            self.keys
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(key);
            self
        }
    }

    #[async_trait]
    impl ApiKeyAuthStore for FakeAuthStore {
        async fn find_by_prefix(
            &self,
            key_prefix: &str,
        ) -> Result<Option<StoredApiKey>, ApiError> {
            Ok(self
                .keys
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .iter()
                .find(|key| key.key_prefix == key_prefix)
                .cloned())
        }

        async fn touch_last_used(
            &self,
            _account_id: AccountId,
            _key_id: ApiKeyId,
            _cutoff: jiff::Timestamp,
        ) -> Result<(), ApiError> {
            Ok(())
        }
    }

    fn mk_service(
        account_id: AccountId,
        user_id: UserId,
        permissions: &[&str],
        rate_limit: RateLimitConfig,
    ) -> (ApiKeyService, StoredApiKey, String) {
        let generated =
            generate_api_key(ApiKeyEnvironment::Live).expect("generate api key");
        let plaintext = generated.plaintext_key.expose_secret().to_owned();
        let stored = StoredApiKey {
            id: ApiKeyId::new().as_uuid(),
            account_id: account_id.as_uuid(),
            created_by_user_id: user_id.as_uuid(),
            environment: ApiKeyEnvironment::Live.as_str().to_owned(),
            key_prefix: generated.key_prefix,
            key_hash: generated.key_hash,
            scopes: json!(["api_keys.read"]),
            rate_limit_per_minute: None,
            expires_at: None,
            last_used_at: Some(jiff::Timestamp::now()),
            revoked_at: None,
        };
        let principal = ResolvedPrincipal {
            user_id,
            name: "Ada Lovelace".to_owned(),
            email: "ada@example.test".to_owned(),
            email_verified_at: None,
            locale: LocaleContext::default(),
            account_id,
            account_kind: AccountKind::Organization,
            role: AccountRole::Owner,
            permissions: permissions.iter().map(|value| (*value).to_owned()).collect(),
            is_platform_admin: true,
        };
        let resolver = Arc::new(StaticPrincipalResolver::new().with_principal(principal));
        let limiter = Arc::new(InMemoryRateLimiter::new(rate_limit.clone()));
        let config = ApiConfig {
            rate_limit,
            ..ApiConfig::default()
        };
        let service = ApiKeyService::new(config, resolver, limiter)
            .with_auth_store_for_tests(Arc::new(FakeAuthStore::default().with_key(stored.clone())));
        (service, stored, plaintext)
    }

    async fn probe(request: Request) -> Json<Value> {
        let actor = request.extension::<ActorContext>().cloned();
        let tenant = request.extension::<TenantContext>().cloned();
        let auth = request.extension::<ApiKeyAuthContext>().cloned();
        let account_context = kit_core::tenancy::current_account_id();
        Json(json!({
            "actor": actor,
            "tenant": tenant,
            "auth": auth,
            "account_context": account_context,
        }))
    }

    /// Simulates a session-authenticated actor with wildcard permissions and a
    /// different active account, which bearer auth must never trust or widen.
    #[derive(Debug, Clone, Copy)]
    struct InjectSessionActor {
        account_id: AccountId,
        user_id: UserId,
    }

    impl Middleware for InjectSessionActor {
        async fn handle(&self, mut request: Request, next: Next) -> laravel::Result<Response> {
            let actor = ActorContext::authenticated(self.user_id, "Session", "session@example.test")
                .with_active_account(
                    self.account_id,
                    AccountKind::Organization,
                    AccountRole::Owner,
                )
                .with_permissions(["*"])
                .with_platform_admin();
            let tenant = TenantContext {
                account_id: self.account_id,
                user_id: self.user_id,
                role: AccountRole::Owner,
            };
            request.extensions_mut().insert(actor);
            request.extensions_mut().insert(tenant);
            Ok(next.run(request).await)
        }
    }

    struct ErrorAuthorizer;

    #[async_trait]
    impl Authorizer for ErrorAuthorizer {
        async fn can(
            &self,
            _actor: &ActorContext,
            _permission: &str,
        ) -> Result<bool, ControlError> {
            Err(ControlError::Backend("boom".to_owned()))
        }
    }

    fn app_with(
        service: ApiKeyService,
        session_account: AccountId,
        session_user: UserId,
        authorizer: Option<Arc<dyn Authorizer>>,
    ) -> Application {
        let mut scope = RequireApiScope::new("api_keys.read");
        if let Some(authorizer) = authorizer {
            scope = scope.with_authorizer(authorizer);
        }
        let auth = AuthenticateApiKey::new(service);
        Application::configure()
            .replace_env(Env::default())
            .with_routing(move |routing, _| {
                let auth = auth.clone();
                let scope = scope.clone();
                routing.routes(move |routes| {
                    routes
                        .get("/api/probe", probe)
                        .middleware((
                            InjectSessionActor {
                                account_id: session_account,
                                user_id: session_user,
                            },
                            auth,
                            scope,
                        ));
                });
            })
            .create()
    }

    fn test_principal_parts() -> (AccountId, UserId) {
        (AccountId::new(), UserId::new())
    }

    #[test]
    fn bearer_header_parsing_is_strict() {
        let token = generate_api_key(ApiKeyEnvironment::Live)
            .unwrap()
            .plaintext_key
            .expose_secret()
            .to_owned();
        assert_eq!(parse_bearer_value(&format!("Bearer {token}")), Some(token.clone()));
        assert_eq!(parse_bearer_value(&format!("bearer {token}")), Some(token.clone()));
        assert_eq!(parse_bearer_value(&format!("BEARER {token}")), Some(token.clone()));
        for invalid in [
            String::new(),
            format!("Basic {token}"),
            format!("Bearer  {token}"),
            format!("Bearer {token} "),
            format!("Bearer {token}\t"),
            format!("Bearer {token} extra"),
            format!("Bearer{}", token),
            format!("Bearer\t{token}"),
            "Bearer".to_owned(),
            "Bearer ".to_owned(),
            "Bearer not-a-key".to_owned(),
            format!("Bearer {token}0"),
        ] {
            assert!(
                parse_bearer_value(&invalid).is_none(),
                "expected rejection for {invalid:?}"
            );
        }
    }

    #[test]
    fn multiple_authorization_headers_are_rejected() {
        let token = generate_api_key(ApiKeyEnvironment::Test)
            .unwrap()
            .plaintext_key
            .expose_secret()
            .to_owned();
        let mut builder = http::Request::builder().uri("/api/probe");
        for _ in 0..2 {
            builder = builder.header("authorization", format!("Bearer {token}"));
        }
        let http_request: http::Request<laravel::axum::body::Body> = builder
            .body(laravel::axum::body::Body::empty())
            .unwrap();
        let request = Request::from_http(http_request);
        assert!(extract_bearer_token(&request).is_none());
    }

    #[test]
    fn duplicate_or_non_ascii_account_headers_are_rejected() {
        let mut builder = http::Request::builder().uri("/api/probe");
        builder = builder.header("x-account-id", AccountId::new().to_string());
        builder = builder.header("x-account-id", AccountId::new().to_string());
        let duplicate: http::Request<laravel::axum::body::Body> = builder
            .body(laravel::axum::body::Body::empty())
            .unwrap();
        let duplicate = Request::from_http(duplicate);
        assert!(extract_requested_account(&duplicate, "x-account-id").is_err());

        let mut builder = http::Request::builder().uri("/api/probe");
        builder = builder.header(
            "x-account-id",
            http::HeaderValue::from_bytes(b"\xff\xfe").expect("opaque header value"),
        );
        let non_ascii: http::Request<laravel::axum::body::Body> = builder
            .body(laravel::axum::body::Body::empty())
            .unwrap();
        let non_ascii = Request::from_http(non_ascii);
        assert!(extract_requested_account(&non_ascii, "x-account-id").is_err());
    }

    #[tokio::test]
    async fn missing_or_malformed_bearer_returns_401_even_with_session_actor() {
        let (account_id, user_id) = test_principal_parts();
        let (service, _stored, _plaintext) = mk_service(
            account_id,
            user_id,
            &["api_keys.read"],
            RateLimitConfig::default(),
        );
        let session_account = AccountId::new();
        let app = app_with(service, session_account, UserId::new(), None);

        let missing = app.get("/api/probe").await;
        missing.assert_status(StatusCode::UNAUTHORIZED);
        let header = missing.header("www-authenticate").unwrap_or_default();
        assert!(header.contains("Bearer realm=\"api\""), "{header}");
        let body = missing.json();
        assert_eq!(body["error"], "invalid api key");
        assert!(body.get("keyPrefix").is_none());
        assert!(body.get("keyHash").is_none());

        let malformed = app
            .get("/api/probe")
            .header("authorization", "Bearer not-a-key")
            .await;
        malformed.assert_status(StatusCode::UNAUTHORIZED);
        assert!(
            malformed
                .header("www-authenticate")
                .unwrap_or_default()
                .contains("Bearer realm=\"api\"")
        );

        let basic = app
            .get("/api/probe")
            .header("authorization", "Basic abc")
            .await;
        basic.assert_status(StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn invalid_account_header_returns_400_and_mismatch_returns_403() {
        let (account_id, user_id) = test_principal_parts();
        let (service, _stored, plaintext) = mk_service(
            account_id,
            user_id,
            &["api_keys.read"],
            RateLimitConfig::default(),
        );
        let app = app_with(service, AccountId::new(), UserId::new(), None);

        let invalid_header = app
            .get("/api/probe")
            .header("authorization", format!("Bearer {plaintext}"))
            .header("x-account-id", "not-a-uuid")
            .await;
        invalid_header.assert_status(StatusCode::BAD_REQUEST);
        assert_eq!(invalid_header.json()["error"], "invalid account header");

        let mismatch = app
            .get("/api/probe")
            .header("authorization", format!("Bearer {plaintext}"))
            .header("x-account-id", AccountId::new().to_string())
            .await;
        mismatch.assert_status(StatusCode::FORBIDDEN);
        assert_eq!(mismatch.json()["error"], "forbidden");
        assert!(mismatch.header("www-authenticate").is_none());
    }

    #[tokio::test]
    async fn valid_bearer_sets_scoped_context_and_ignores_session_widening() {
        let (account_id, user_id) = test_principal_parts();
        let (service, stored, plaintext) = mk_service(
            account_id,
            user_id,
            &["api_keys.read", "billing.manage"],
            RateLimitConfig::default(),
        );
        let session_account = AccountId::new();
        let session_user = UserId::new();
        let app = app_with(service, session_account, session_user, None);

        let response = app
            .get("/api/probe")
            .header("authorization", format!("Bearer {plaintext}"))
            .header("x-account-id", account_id.to_string())
            .await;
        response.assert_status(StatusCode::OK);
        assert_eq!(response.header("x-ratelimit-limit").unwrap(), "60");
        assert_eq!(response.header("x-ratelimit-remaining").unwrap(), "59");
        assert!(response.header("x-ratelimit-reset").is_some());
        assert!(response.header("retry-after").is_none());

        let body = response.json();
        assert_eq!(body["tenant"]["account_id"], account_id.to_string());
        assert_eq!(body["tenant"]["user_id"], user_id.to_string());
        assert_eq!(body["actor"]["active_account_id"], account_id.to_string());
        assert_eq!(body["actor"]["is_platform_admin"], false);
        assert_eq!(body["account_context"], account_id.to_string());
        let permissions = body["actor"]["permissions"].as_array().unwrap();
        assert_eq!(permissions, &vec![json!("api_keys.read")]);
        assert_eq!(body["auth"]["api_key_id"], stored.id.to_string());
        assert_eq!(body["auth"]["account_id"], account_id.to_string());
        assert_eq!(body["auth"]["key_prefix"], stored.key_prefix);
        assert_eq!(body["auth"]["environment"], "live");
        assert!(body.get("keyHash").is_none());
        assert!(body.to_string().find("key_hash").is_none());
        // Session account never leaks into resulting contexts.
        assert!(
            body.to_string()
                .find(&session_account.to_string())
                .is_none(),
            "{body}"
        );
        assert!(
            body.to_string()
                .find(&session_user.to_string())
                .is_none(),
            "{body}"
        );
    }

    #[tokio::test]
    async fn revoked_or_expired_or_wrong_secret_returns_generic_401() {
        let account_id = AccountId::new();
        let user_id = UserId::new();
        let generated = generate_api_key(ApiKeyEnvironment::Test).unwrap();
        let plaintext = generated.plaintext_key.expose_secret().to_owned();
        let mut stored = StoredApiKey {
            id: ApiKeyId::new().as_uuid(),
            account_id: account_id.as_uuid(),
            created_by_user_id: user_id.as_uuid(),
            environment: "test".to_owned(),
            key_prefix: generated.key_prefix.clone(),
            key_hash: generated.key_hash.clone(),
            scopes: json!(["api_keys.read"]),
            rate_limit_per_minute: None,
            expires_at: None,
            last_used_at: Some(jiff::Timestamp::now()),
            revoked_at: Some(jiff::Timestamp::now()),
        };
        let principal = ResolvedPrincipal {
            user_id,
            name: "Ada".to_owned(),
            email: "ada@example.test".to_owned(),
            email_verified_at: None,
            locale: LocaleContext::default(),
            account_id,
            account_kind: AccountKind::Organization,
            role: AccountRole::Owner,
            permissions: ["api_keys.read"].into_iter().map(ToOwned::to_owned).collect(),
            is_platform_admin: false,
        };
        let resolver = Arc::new(StaticPrincipalResolver::new().with_principal(principal));
        let limiter = Arc::new(InMemoryRateLimiter::new(RateLimitConfig::default()));
        let revoked_service = ApiKeyService::new(
            ApiConfig::default(),
            resolver.clone(),
            limiter.clone(),
        )
        .with_auth_store_for_tests(Arc::new(
            FakeAuthStore::default().with_key(stored.clone()),
        ));
        let revoked_app = app_with(revoked_service, AccountId::new(), UserId::new(), None);
        let revoked = revoked_app
            .get("/api/probe")
            .header("authorization", format!("Bearer {plaintext}"))
            .await;
        revoked.assert_status(StatusCode::UNAUTHORIZED);
        assert_eq!(revoked.json()["error"], "invalid api key");
        let revoked_body = revoked.text();
        assert!(!revoked_body.contains(&generated.key_prefix));
        assert!(!revoked_body.contains(&plaintext));
        assert!(!revoked_body.contains(&generated.key_hash));

        stored.revoked_at = None;
        stored.expires_at = Some(jiff::Timestamp::now() - jiff::SignedDuration::from_secs(5));
        let expired_service = ApiKeyService::new(
            ApiConfig::default(),
            resolver.clone(),
            limiter.clone(),
        )
        .with_auth_store_for_tests(Arc::new(
            FakeAuthStore::default().with_key(stored.clone()),
        ));
        let expired_app = app_with(expired_service, AccountId::new(), UserId::new(), None);
        let expired = expired_app
            .get("/api/probe")
            .header("authorization", format!("Bearer {plaintext}"))
            .await;
        expired.assert_status(StatusCode::UNAUTHORIZED);

        stored.expires_at = None;
        let wrong_secret = format!(
            "{}_0000000000000000000000000000000000000000000000000000000000000000",
            generated.key_prefix
        );
        let wrong_service = ApiKeyService::new(ApiConfig::default(), resolver, limiter)
            .with_auth_store_for_tests(Arc::new(FakeAuthStore::default().with_key(stored)));
        let wrong_app = app_with(wrong_service, AccountId::new(), UserId::new(), None);
        let wrong = wrong_app
            .get("/api/probe")
            .header("authorization", format!("Bearer {wrong_secret}"))
            .await;
        wrong.assert_status(StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn rate_limit_returns_429_with_headers_and_retry_after() {
        let (account_id, user_id) = test_principal_parts();
        let rate_limit = RateLimitConfig {
            default_key_limit: 1,
            max_key_limit: 5,
            account_limit: 10,
            window_secs: 60,
        };
        let (service, _stored, plaintext) =
            mk_service(account_id, user_id, &["api_keys.read"], rate_limit);
        let app = app_with(service, AccountId::new(), UserId::new(), None);

        let first = app
            .get("/api/probe")
            .header("authorization", format!("Bearer {plaintext}"))
            .await;
        first.assert_status(StatusCode::OK);
        assert_eq!(first.header("x-ratelimit-limit").unwrap(), "1");
        assert_eq!(first.header("x-ratelimit-remaining").unwrap(), "0");

        let second = app
            .get("/api/probe")
            .header("authorization", format!("Bearer {plaintext}"))
            .await;
        second.assert_status(StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(second.header("x-ratelimit-limit").unwrap(), "1");
        assert_eq!(second.header("x-ratelimit-remaining").unwrap(), "0");
        assert!(second.header("x-ratelimit-reset").is_some());
        let retry_after = second.header("retry-after").unwrap().to_owned();
        assert!(retry_after.parse::<u64>().unwrap() >= 1);
        let body = second.json();
        assert_eq!(body["error"], "rate limit exceeded");
        assert!(body["retryAfter"].as_u64().unwrap() >= 1);
    }

    #[tokio::test]
    async fn require_api_scope_returns_403_for_missing_scope_and_500_for_backend_failure() {
        let (account_id, user_id) = test_principal_parts();
        let (service, _stored, plaintext) = mk_service(
            account_id,
            user_id,
            &["api_keys.read"],
            RateLimitConfig::default(),
        );
        let app = app_with(service, AccountId::new(), UserId::new(), None);

        // Key lacks `billing.manage`: read scope still passes here, so exercise
        // helper directly with a fresh request extension.
        let mut http_request = http::Request::builder()
            .uri("/api/probe")
            .body(laravel::axum::body::Body::empty())
            .unwrap();
        let actor = ActorContext::authenticated(user_id, "Ada", "ada@example.test")
            .with_permissions(["api_keys.read"]);
        http_request.extensions_mut().insert(actor);
        let request = Request::from_http(http_request);
        let allowed = require_api_permission(
            &request,
            &ActorPermissionAuthorizer,
            "api_keys.read",
        )
        .await;
        assert!(allowed.is_ok());
        let forbidden = require_api_permission(
            &request,
            &ActorPermissionAuthorizer,
            "billing.manage",
        )
        .await;
        assert_eq!(forbidden.unwrap_err().status(), StatusCode::FORBIDDEN);

        let missing_request = Request::from_http(
            http::Request::builder()
                .uri("/api/probe")
                .body(laravel::axum::body::Body::empty())
                .unwrap(),
        );
        let missing = require_api_permission(
            &missing_request,
            &ActorPermissionAuthorizer,
            "api_keys.read",
        )
        .await;
        assert_eq!(missing.unwrap_err().status(), StatusCode::UNAUTHORIZED);

        let backend_error = require_api_permission(&request, &ErrorAuthorizer, "api_keys.read").await;
        assert_eq!(
            backend_error.unwrap_err().status(),
            StatusCode::INTERNAL_SERVER_ERROR
        );

        let valid = app
            .get("/api/probe")
            .header("authorization", format!("Bearer {plaintext}"))
            .await;
        valid.assert_status(StatusCode::OK);
    }
}
