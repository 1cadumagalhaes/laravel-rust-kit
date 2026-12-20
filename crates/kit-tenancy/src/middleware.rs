//! HTTP middleware and broadcast-channel authorization for tenants.
//!
//! The middleware trusts only the [`AuthenticatedUser`] request extension
//! inserted by the authentication layer. The client-supplied `x-account-id`
//! header names the requested account only; membership is always verified
//! through the `app_account_role` lookup before tenant context is attached.

use std::str::FromStr;

use kit_core::i18n::{IsoDateTime, LocaleContext};
use kit_core::tenancy::{
    ACCOUNT_ID_CONTEXT_KEY, AccountKind, ActorContext, TENANT_CONTEXT_KEY, TenantContext, UserId,
};
use laravel::db;
use laravel::http::{Middleware, Next, Request, Response, StatusCode};
use laravel::routing::Params;

use crate::db::membership_role;
use crate::error::TenancyServiceError;
use crate::rbac::RbacService;

/// Default header carrying the requested account identifier.
pub const DEFAULT_ACCOUNT_HEADER: &str = "x-account-id";

/// The signed-in user inserted into request extensions by authentication.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthenticatedUser {
    /// Signed-in user identifier.
    pub user_id: UserId,
    /// Display name.
    pub name: String,
    /// E-mail address.
    pub email: String,
    /// When the e-mail address was verified.
    pub email_verified_at: Option<IsoDateTime>,
    /// Locale and timezone preferences.
    pub locale: LocaleContext,
    /// Whether the user may bypass account-level tenancy as platform admin.
    pub is_platform_admin: bool,
}

impl AuthenticatedUser {
    /// Build an authenticated user with default locale and no platform
    /// administrator privileges.
    #[must_use]
    pub fn new(user_id: UserId, name: impl Into<String>, email: impl Into<String>) -> Self {
        Self {
            user_id,
            name: name.into(),
            email: email.into(),
            email_verified_at: None,
            locale: LocaleContext::default(),
            is_platform_admin: false,
        }
    }

    /// Record when the user's e-mail address was verified.
    #[must_use]
    pub fn with_email_verified_at(mut self, at: impl Into<Option<IsoDateTime>>) -> Self {
        self.email_verified_at = at.into();
        self
    }

    /// Attach locale and timezone preferences.
    #[must_use]
    pub fn with_locale(mut self, locale: LocaleContext) -> Self {
        self.locale = locale;
        self
    }

    /// Mark the user as a platform administrator.
    #[must_use]
    pub fn with_platform_admin(mut self) -> Self {
        self.is_platform_admin = true;
        self
    }
}

/// Middleware that resolves and verifies the active tenant for a request.
#[derive(Debug, Clone)]
pub struct RequireTenant {
    rbac: RbacService,
    header_name: String,
}

impl RequireTenant {
    /// Build the middleware against the shared RBAC backend.
    #[must_use]
    pub fn new(rbac: RbacService) -> Self {
        Self {
            rbac,
            header_name: DEFAULT_ACCOUNT_HEADER.to_owned(),
        }
    }

    /// Override the header that carries the requested account identifier.
    #[must_use]
    pub fn with_header_name(mut self, name: impl Into<String>) -> Self {
        self.header_name = name.into();
        self
    }
}

impl Middleware for RequireTenant {
    async fn handle(&self, mut request: Request, next: Next) -> laravel::Result<Response> {
        let Some(user) = request.extension::<AuthenticatedUser>().cloned() else {
            return Ok(Response::new((
                StatusCode::UNAUTHORIZED,
                "authentication required",
            )));
        };

        let Some(requested) = request.header(&self.header_name) else {
            return Ok(Response::new((
                StatusCode::BAD_REQUEST,
                format!("missing {} header", self.header_name),
            )));
        };
        let Ok(account_id) = kit_core::tenancy::AccountId::parse(requested.trim()) else {
            return Ok(Response::new((
                StatusCode::BAD_REQUEST,
                format!("invalid {} header", self.header_name),
            )));
        };

        // Never trust the header alone: a single `verified_subject` call
        // verifies the membership row, reads the member's role, and builds the
        // team-scoped RBAC subject used for the permission lookup.
        let subject = match self.rbac.verified_subject(user.user_id, account_id).await {
            Ok(subject) => subject,
            Err(TenancyServiceError::NotAMember { .. }) => {
                return Ok(Response::new((
                    StatusCode::FORBIDDEN,
                    "user is not a member of the requested account",
                )));
            }
            Err(error) => return Err(error.into()),
        };

        let account_uuid = account_id.as_uuid();
        let kind = db::query!(
            "SELECT kind FROM accounts WHERE id = {account_uuid}"
        )
        .scalar::<String>()
        .await?;
        let Some(kind) = kind else {
            return Ok(Response::new((
                StatusCode::FORBIDDEN,
                "requested account is unavailable",
            )));
        };
        let kind = AccountKind::from_str(&kind).map_err(|error| {
            laravel::Error::msg(format!("invalid account kind `{kind}`: {error}"))
        })?;

        let role = subject.role().clone();
        let permissions = self.rbac.effective_permissions(&subject).await?;

        let tenant = TenantContext {
            account_id,
            user_id: user.user_id,
            role: role.clone(),
        };
        let actor = ActorContext::authenticated(
            user.user_id,
            user.name.clone(),
            user.email.clone(),
        )
        .with_email_verified_at(user.email_verified_at)
        .with_locale(user.locale)
        .with_active_account(account_id, kind, role)
        .with_permissions(permissions);
        let actor = if user.is_platform_admin {
            actor.with_platform_admin()
        } else {
            actor
        };

        laravel::context::add(ACCOUNT_ID_CONTEXT_KEY, account_id.to_string());
        laravel::context::add(TENANT_CONTEXT_KEY, tenant.clone());
        request.extensions_mut().insert(tenant);
        request.extensions_mut().insert(actor);

        Ok(next.run(request).await)
    }
}

/// Channel authorization callback for private `account.{account_id}.*`
/// channels.
///
/// Membership is resolved through the same `app_account_role` lookup used by
/// the HTTP middleware, so a non-member is denied even when they know the
/// account UUID.
///
/// # Errors
///
/// Returns a database error when the membership lookup fails.
pub async fn authorize_account_channel(
    Params(account_id): Params<String>,
    request: Request,
) -> laravel::Result<bool> {
    let Ok(account_id) = kit_core::tenancy::AccountId::parse(account_id.trim()) else {
        return Ok(false);
    };
    let Some(user) = request.extension::<AuthenticatedUser>().cloned() else {
        return Ok(false);
    };
    Ok(membership_role(account_id, user.user_id).await?.is_some())
}
