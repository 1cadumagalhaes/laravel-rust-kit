//! Reusable HTTP tenant resolution middleware helper and web route handlers for
//! `kit-tenancy`.
//!
//! [`attach_tenant_context`] resolves the active account from the
//! `x-account-id` header, the `active_account_id` session value, or the user's
//! first personal/organization account, verifies membership through the RBAC
//! backend, and inserts [`ActorContext`] and [`TenantContext`] request
//! extensions. [`register_web_routes`] mounts the authenticated account,
//! membership, and invitation endpoints.

use std::str::FromStr;
use std::sync::Arc;

use kit_core::mail::{AuthMailConfig, AuthMailDriver, AuthMailer, LaravelAuthMailer};
use kit_core::tenancy::{
    ACCOUNT_ID_CONTEXT_KEY, AccountId, AccountKind, AccountRole, ActorContext,
    TENANT_CONTEXT_KEY, TenantContext, UserId,
};
use laravel::container::Inject;
use laravel::db;
use laravel::http::{IntoResponse, Json, Request, Response, StatusCode};
use laravel::routing::{Params, Router};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::config::{
    PERM_ACCOUNT_DELETE, PERM_ACCOUNT_READ, PERM_ACCOUNT_UPDATE, PERM_INVITATIONS_REVOKE,
    PERM_MEMBERS_INVITE, PERM_MEMBERS_READ, PERM_MEMBERS_REMOVE, PERM_MEMBERS_UPDATE_ROLE,
};
use crate::db::with_tenant_tx;
use crate::error::TenancyServiceError;
use crate::middleware::{AuthenticatedUser, DEFAULT_ACCOUNT_HEADER};
use crate::rbac::RbacService;
use crate::service::TenancyService;

/// Session key storing the active account selected by `/account/switch`.
const ACTIVE_ACCOUNT_SESSION_KEY: &str = "active_account_id";

/// Resolve and attach the active tenant and actor context for an authenticated
/// user.
///
/// Inserts the [`AuthenticatedUser`] into request extensions, lists the user's
/// accounts (creating a personal account when the configured account mode
/// allows it and the user has none), and selects the target account from the
/// `x-account-id` header, the `active_account_id` session value, the personal
/// account, or the first account. The selection is always verified through
/// [`RbacService::verified_subject`]; an explicit `x-account-id` header naming
/// an account the user does not belong to returns `403 Forbidden`.
///
/// On success the verified [`TenantContext`] and [`ActorContext`] are inserted
/// into request extensions and the account id/tenant are published to
/// [`laravel::context`]. When the user has no accounts at all, an authenticated
/// [`ActorContext`] without an active account is inserted and `Ok(None)` is
/// returned.
///
/// # Errors
///
/// Returns a Laravel error when the services cannot be resolved, when listing
/// accounts or loading effective permissions fails, or `403` when an explicit
/// `x-account-id` header names an account the user cannot access.
pub async fn attach_tenant_context(
    request: &mut Request,
    user: AuthenticatedUser,
) -> laravel::Result<Option<AccountId>> {
    let tenancy = laravel::resolve::<TenancyService>().await?;
    let rbac = laravel::resolve::<RbacService>().await?;

    request.extensions_mut().insert(user.clone());

    let mut accounts = tenancy
        .list_user_accounts(user.user_id)
        .await
        .map_err(laravel::Error::from)?;
    if accounts.is_empty() && tenancy.config().account_mode.creates_personal_account() {
        tenancy
            .ensure_personal_account(user.user_id, &user.name)
            .await
            .map_err(laravel::Error::from)?;
        accounts = tenancy
            .list_user_accounts(user.user_id)
            .await
            .map_err(laravel::Error::from)?;
    }

    let header_account = parse_account_header(request.header(DEFAULT_ACCOUNT_HEADER))
        .map_err(laravel::abort)?;

    let mut selected = None;
    if let Some(header_id) = header_account {
        match rbac.verified_subject(user.user_id, header_id).await {
            Ok(subject) => selected = Some(subject),
            Err(TenancyServiceError::NotAMember { .. }) => {
                return Err(laravel::abort(StatusCode::FORBIDDEN));
            }
            Err(error) => return Err(laravel::Error::from(error)),
        }
    } else {
        let mut candidates: Vec<AccountId> = Vec::new();
        if let Some(session_id) = session_active_account(request) {
            candidates.push(session_id);
        }
        if let Some(personal) = accounts
            .iter()
            .find(|account| account.kind == AccountKind::Personal)
        {
            candidates.push(personal.id);
        }
        if let Some(first) = accounts.first() {
            candidates.push(first.id);
        }

        let mut seen: Vec<AccountId> = Vec::new();
        for candidate in candidates {
            if seen.contains(&candidate) {
                continue;
            }
            seen.push(candidate);
            match rbac.verified_subject(user.user_id, candidate).await {
                Ok(subject) => {
                    selected = Some(subject);
                    break;
                }
                Err(TenancyServiceError::NotAMember { .. }) => continue,
                Err(error) => return Err(laravel::Error::from(error)),
            }
        }
    }

    let Some(subject) = selected else {
        request.extensions_mut().insert(base_actor(&user));
        return Ok(None);
    };

    let account_id = subject.account_id();
    let account_uuid = account_id.as_uuid();
    let kind = db::query!("SELECT kind FROM accounts WHERE id = {account_uuid}")
        .scalar::<String>()
        .await?
        .ok_or_else(|| laravel::abort(StatusCode::FORBIDDEN))?;
    let kind = AccountKind::from_str(&kind)
        .map_err(|error| laravel::Error::msg(format!("invalid account kind `{kind}`: {error}")))?;
    let role = subject.role().clone();
    let permissions = rbac
        .effective_permissions(&subject)
        .await
        .map_err(laravel::Error::from)?;

    let tenant = TenantContext {
        account_id,
        user_id: user.user_id,
        role: role.clone(),
    };
    let mut actor =
        ActorContext::authenticated(user.user_id, user.name.clone(), user.email.clone())
            .with_email_verified_at(user.email_verified_at)
            .with_locale(user.locale.clone())
            .with_active_account(account_id, kind, role)
            .with_permissions(permissions);
    if user.is_platform_admin {
        actor = actor.with_platform_admin();
    }

    laravel::context::add(ACCOUNT_ID_CONTEXT_KEY, account_id.to_string());
    laravel::context::add(TENANT_CONTEXT_KEY, tenant.clone());
    request.extensions_mut().insert(tenant);
    request.extensions_mut().insert(actor);

    Ok(Some(account_id))
}

/// Register the authenticated tenancy web routes.
///
/// Missing authentication extensions return `401 Unauthorized`; account-scoped
/// handlers require an active account and the exact tenancy permission
/// (`403 Forbidden` otherwise). `POST /organizations` and
/// `POST /invitations/accept` require only an authenticated user.
pub fn register_web_routes(route: &mut Router) {
    route.post("/account/switch", switch_account);
    route.get("/organizations/settings", show_organization_settings);
    route.get("/settings/account", show_organization_settings);
    route.post("/organizations", create_organization);
    route.put("/organizations/settings", update_organization_settings);
    route.delete("/organizations", delete_organization);
    route.get("/organizations/members", show_members);
    route.get("/settings/members", show_members);
    route.patch("/organizations/members/{id}", update_member_role);
    route.delete("/organizations/members/{id}", remove_member);
    route.get("/organizations/invitations", show_invitations);
    route.post("/organizations/invitations", create_invitation);
    route.delete("/organizations/invitations/{id}", revoke_invitation);
    route.post("/invitations/accept", accept_invitation);
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

async fn switch_account(rbac: Inject<RbacService>, request: Request) -> Response {
    let user = match authenticated_user(&request) {
        Ok(user) => user,
        Err(response) => return response,
    };
    let input = match parse_body_map(&request) {
        Ok(input) => input,
        Err(response) => return response,
    };
    let account_id =
        match required_account_id(&input, &["accountId", "account_id"], "invalid account id") {
            Ok(account_id) => account_id,
            Err(response) => return response,
        };

    match rbac.verified_subject(user.user_id, account_id).await {
        Ok(_) => {
            remember_active_account(&request, account_id);
            if is_inertia_request(&request) {
                let location = safe_referer_path(&request, "/dashboard");
                return inertia_redirect(&location);
            }
            Json(json!({ "accountId": account_id.to_string() })).into_response()
        }
        Err(error) => tenancy_error_response(&error),
    }
}

async fn show_organization_settings(
    tenancy: Inject<TenancyService>,
    request: Request,
) -> Response {
    let (account_id, user_id) = match require_active_permission(&request, PERM_ACCOUNT_READ) {
        Ok(context) => context,
        Err(response) => return response,
    };
    match tenancy
        .account_settings_page_props(account_id, user_id)
        .await
    {
        Ok(props) => laravel::inertia::render("Organizations/Settings", props).into_response(),
        Err(error) => tenancy_error_response(&error),
    }
}

async fn create_organization(tenancy: Inject<TenancyService>, request: Request) -> Response {
    let user = match authenticated_user(&request) {
        Ok(user) => user,
        Err(response) => return response,
    };
    let input = match parse_body_map(&request) {
        Ok(input) => input,
        Err(response) => return response,
    };
    let name = match required_non_empty(&input, &["name"], "organization name is required") {
        Ok(name) => name,
        Err(response) => return response,
    };
    let slug = optional_non_empty(&input, &["slug"])
        .unwrap_or_else(|| organization_slug_from_name(&name));

    match tenancy.create_organization(user.user_id, &name, &slug).await {
        Ok(account) => {
            remember_active_account(&request, account.id);
            if is_inertia_request(&request) {
                return inertia_redirect("/organizations/settings");
            }
            (
                StatusCode::CREATED,
                Json(json!({ "account": account })),
            )
                .into_response()
        }
        Err(error) => tenancy_error_response(&error),
    }
}

async fn update_organization_settings(
    tenancy: Inject<TenancyService>,
    request: Request,
) -> Response {
    let (account_id, user_id) = match require_active_permission(&request, PERM_ACCOUNT_UPDATE) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let input = match parse_body_map(&request) {
        Ok(input) => input,
        Err(response) => return response,
    };
    let name = match required_non_empty(&input, &["name"], "account name is required") {
        Ok(name) => name,
        Err(response) => return response,
    };
    let slug = optional_non_empty(&input, &["slug"])
        .unwrap_or_else(|| organization_slug_from_name(&name));

    match tenancy
        .update_account(account_id, user_id, &name, &slug)
        .await
    {
        Ok(account) => {
            if is_inertia_request(&request) {
                inertia_redirect("/organizations/settings")
            } else {
                Json(json!({ "account": account })).into_response()
            }
        }
        Err(error) => tenancy_error_response(&error),
    }
}

async fn delete_organization(tenancy: Inject<TenancyService>, request: Request) -> Response {
    let (account_id, user_id) = match require_active_permission(&request, PERM_ACCOUNT_DELETE) {
        Ok(context) => context,
        Err(response) => return response,
    };
    match tenancy.delete_account(account_id, user_id).await {
        Ok(()) => {
            if is_inertia_request(&request) {
                inertia_redirect("/dashboard")
            } else {
                StatusCode::NO_CONTENT.into_response()
            }
        }
        Err(error) => tenancy_error_response(&error),
    }
}

async fn show_members(tenancy: Inject<TenancyService>, request: Request) -> Response {
    let (account_id, user_id) = match require_active_permission(&request, PERM_MEMBERS_READ) {
        Ok(context) => context,
        Err(response) => return response,
    };
    match tenancy.members_page_props(account_id, user_id).await {
        Ok(props) => laravel::inertia::render("Organizations/Members", props).into_response(),
        Err(error) => tenancy_error_response(&error),
    }
}

async fn show_invitations(tenancy: Inject<TenancyService>, request: Request) -> Response {
    let (account_id, user_id) = match require_active_permission(&request, PERM_MEMBERS_READ) {
        Ok(context) => context,
        Err(response) => return response,
    };
    match tenancy.members_page_props(account_id, user_id).await {
        Ok(props) => laravel::inertia::render("Organizations/Invitations", props).into_response(),
        Err(error) => tenancy_error_response(&error),
    }
}

async fn update_member_role(
    tenancy: Inject<TenancyService>,
    params: Params<String>,
    request: Request,
) -> Response {
    let (account_id, actor_user_id) =
        match require_active_permission(&request, PERM_MEMBERS_UPDATE_ROLE) {
            Ok(context) => context,
            Err(response) => return response,
        };
    let target_uuid = match Uuid::parse_str(params.0.trim()) {
        Ok(uuid) => uuid,
        Err(_) => return error_json(StatusCode::UNPROCESSABLE_ENTITY, "invalid member id"),
    };
    let input = match parse_body_map(&request) {
        Ok(input) => input,
        Err(response) => return response,
    };
    let role_raw = match required_non_empty(&input, &["role"], "role is required") {
        Ok(role) => role,
        Err(response) => return response,
    };
    let new_role = match AccountRole::from_str(&role_raw) {
        Ok(role) => role,
        Err(_) => return error_json(StatusCode::UNPROCESSABLE_ENTITY, "invalid role"),
    };
    let target_user_id = match resolve_member_user_id(account_id, target_uuid).await {
        Ok(Some(user_id)) => user_id,
        Ok(None) => return error_json(StatusCode::NOT_FOUND, "member not found"),
        Err(response) => return response,
    };

    match tenancy
        .update_member_role(account_id, actor_user_id, target_user_id, &new_role)
        .await
    {
        Ok(member) => {
            if is_inertia_request(&request) {
                inertia_redirect("/organizations/members")
            } else {
                Json(json!({ "member": member })).into_response()
            }
        }
        Err(error) => tenancy_error_response(&error),
    }
}

async fn remove_member(
    tenancy: Inject<TenancyService>,
    params: Params<String>,
    request: Request,
) -> Response {
    let (account_id, actor_user_id) =
        match require_active_permission(&request, PERM_MEMBERS_REMOVE) {
            Ok(context) => context,
            Err(response) => return response,
        };
    let target_uuid = match Uuid::parse_str(params.0.trim()) {
        Ok(uuid) => uuid,
        Err(_) => return error_json(StatusCode::UNPROCESSABLE_ENTITY, "invalid member id"),
    };
    let target_user_id = match resolve_member_user_id(account_id, target_uuid).await {
        Ok(Some(user_id)) => user_id,
        Ok(None) => return error_json(StatusCode::NOT_FOUND, "member not found"),
        Err(response) => return response,
    };

    match tenancy
        .remove_member(account_id, actor_user_id, target_user_id)
        .await
    {
        Ok(()) => {
            if is_inertia_request(&request) {
                inertia_redirect("/organizations/members")
            } else {
                StatusCode::NO_CONTENT.into_response()
            }
        }
        Err(error) => tenancy_error_response(&error),
    }
}

async fn create_invitation(tenancy: Inject<TenancyService>, request: Request) -> Response {
    let (account_id, actor_user_id) =
        match require_active_permission(&request, PERM_MEMBERS_INVITE) {
            Ok(context) => context,
            Err(response) => return response,
        };
    let input = match parse_body_map(&request) {
        Ok(input) => input,
        Err(response) => return response,
    };
    let email = match required_non_empty(&input, &["email"], "email is required") {
        Ok(email) => email,
        Err(response) => return response,
    };
    let role_raw = optional_non_empty(&input, &["role"]).unwrap_or_else(|| "member".to_owned());
    let role = match AccountRole::from_str(&role_raw) {
        Ok(role) => role,
        Err(_) => return error_json(StatusCode::UNPROCESSABLE_ENTITY, "invalid role"),
    };
    let inviter = inviter_name(&request);
    let mailer = match invitation_mailer().await {
        Ok(mailer) => mailer,
        Err(response) => return response,
    };

    match tenancy
        .create_invitation(
            account_id,
            actor_user_id,
            &inviter,
            &email,
            &role,
            mailer.as_ref(),
        )
        .await
    {
        Ok(created) => {
            if is_inertia_request(&request) {
                return inertia_redirect("/organizations/invitations");
            }
            (
                StatusCode::CREATED,
                Json(json!({ "invitation": created.invitation })),
            )
                .into_response()
        }
        Err(error) => tenancy_error_response(&error),
    }
}

async fn revoke_invitation(
    tenancy: Inject<TenancyService>,
    params: Params<String>,
    request: Request,
) -> Response {
    let (account_id, actor_user_id) =
        match require_active_permission(&request, PERM_INVITATIONS_REVOKE) {
            Ok(context) => context,
            Err(response) => return response,
        };
    let invitation_id = match crate::dto::InvitationId::parse(params.0.trim()) {
        Ok(id) => id,
        Err(_) => return error_json(StatusCode::UNPROCESSABLE_ENTITY, "invalid invitation id"),
    };

    match tenancy
        .revoke_invitation(account_id, actor_user_id, invitation_id)
        .await
    {
        Ok(()) => {
            if is_inertia_request(&request) {
                inertia_redirect("/organizations/invitations")
            } else {
                StatusCode::NO_CONTENT.into_response()
            }
        }
        Err(error) => tenancy_error_response(&error),
    }
}

async fn accept_invitation(tenancy: Inject<TenancyService>, request: Request) -> Response {
    let user = match authenticated_user(&request) {
        Ok(user) => user,
        Err(response) => return response,
    };
    let input = match parse_body_map(&request) {
        Ok(input) => input,
        Err(response) => return response,
    };
    let account_id =
        match required_account_id(&input, &["account_id", "accountId"], "invalid account id") {
            Ok(account_id) => account_id,
            Err(response) => return response,
        };
    let token = match required_non_empty(&input, &["token"], "token is required") {
        Ok(token) => token,
        Err(response) => return response,
    };

    match tenancy
        .accept_invitation(account_id, user.user_id, &token)
        .await
    {
        Ok(member) => {
            if is_inertia_request(&request) {
                inertia_redirect("/dashboard")
            } else {
                Json(json!({ "member": member })).into_response()
            }
        }
        Err(error) => tenancy_error_response(&error),
    }
}

// ---------------------------------------------------------------------------
// Inertia response helpers
// ---------------------------------------------------------------------------

fn is_inertia_request(request: &Request) -> bool {
    request.header("x-inertia").is_some()
}

fn inertia_redirect(location: &str) -> Response {
    laravel::http::Redirect::to(location)
        .status(StatusCode::SEE_OTHER)
        .into_response()
}

/// Extract a safe relative path (path plus query) from the request's `Referer`.
///
/// Accepts a relative reference that starts with a single `/` (never `//` or `/\`),
/// or an absolute URL whose scheme and authority match this request's origin.
/// Anything else falls back to `fallback`.
fn safe_referer_path(request: &Request, fallback: &str) -> String {
    let Some(raw) = request.header("referer") else {
        return fallback.to_owned();
    };
    let referer = raw.trim();
    if referer.is_empty() {
        return fallback.to_owned();
    }
    if let Some(path) = relative_referer_path(referer) {
        return path;
    }
    let Ok(uri) = referer.parse::<http::Uri>() else {
        return fallback.to_owned();
    };
    let (Some(scheme), Some(authority)) = (uri.scheme_str(), uri.authority()) else {
        return fallback.to_owned();
    };
    let Ok(origin) = request.origin().parse::<http::Uri>() else {
        return fallback.to_owned();
    };
    let same_scheme = origin
        .scheme_str()
        .is_some_and(|value| value.eq_ignore_ascii_case(scheme));
    let same_authority = origin
        .authority()
        .is_some_and(|value| value.as_str().eq_ignore_ascii_case(authority.as_str()));
    if !same_scheme || !same_authority {
        return fallback.to_owned();
    }
    match uri.path_and_query() {
        Some(path_and_query) if relative_referer_path(path_and_query.as_str()).is_some() => {
            path_and_query.as_str().to_owned()
        }
        _ => fallback.to_owned(),
    }
}

fn relative_referer_path(referer: &str) -> Option<String> {
    if !referer.starts_with('/') || referer.starts_with("//") || referer.starts_with("/\\") {
        return None;
    }
    Some(referer.to_owned())
}

// ---------------------------------------------------------------------------
// Auth, tenant, and error mapping helpers
// ---------------------------------------------------------------------------

fn base_actor(user: &AuthenticatedUser) -> ActorContext {
    let actor =
        ActorContext::authenticated(user.user_id, user.name.clone(), user.email.clone())
            .with_email_verified_at(user.email_verified_at)
            .with_locale(user.locale.clone());
    if user.is_platform_admin {
        actor.with_platform_admin()
    } else {
        actor
    }
}

fn session_active_account(request: &Request) -> Option<AccountId> {
    let session = request.session().ok()?;
    let raw: String = session.get(ACTIVE_ACCOUNT_SESSION_KEY)?;
    AccountId::parse(raw.trim()).ok()
}

fn remember_active_account(request: &Request, account_id: AccountId) {
    if let Ok(session) = request.session() {
        session.put(ACTIVE_ACCOUNT_SESSION_KEY, account_id.to_string());
    }
}

fn authenticated_user(request: &Request) -> Result<AuthenticatedUser, Response> {
    if let Some(user) = request.extension::<AuthenticatedUser>() {
        return Ok(user.clone());
    }
    if let Some(actor) = request.extension::<ActorContext>()
        && let Some(user_id) = actor.user_id
        && actor.is_authenticated()
    {
        let mut user = AuthenticatedUser::new(user_id, actor.name.clone(), actor.email.clone());
        user.email_verified_at = actor.email_verified_at;
        user.locale = actor.locale.clone();
        user.is_platform_admin = actor.is_platform_admin;
        return Ok(user);
    }
    Err(error_json(
        StatusCode::UNAUTHORIZED,
        "authentication required",
    ))
}

fn require_actor(request: &Request) -> Result<ActorContext, Response> {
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
    Ok(actor.clone())
}

fn require_active_permission(
    request: &Request,
    permission: &str,
) -> Result<(AccountId, UserId), Response> {
    let actor = require_actor(request)?;
    let Some(user_id) = actor.user_id else {
        return Err(error_json(
            StatusCode::UNAUTHORIZED,
            "authentication required",
        ));
    };
    let account_id = actor.active_account_id.or_else(|| {
        request
            .extension::<TenantContext>()
            .map(|tenant| tenant.account_id)
    });
    let Some(account_id) = account_id else {
        return Err(error_json(
            StatusCode::FORBIDDEN,
            "active account required",
        ));
    };
    if !actor.has_permission(permission) {
        return Err(error_json(StatusCode::FORBIDDEN, "forbidden"));
    }
    Ok((account_id, user_id))
}

fn inviter_name(request: &Request) -> String {
    if let Some(user) = request.extension::<AuthenticatedUser>() {
        return user.name.clone();
    }
    request
        .extension::<ActorContext>()
        .map_or_else(|| "Someone".to_owned(), |actor| actor.name.clone())
}

async fn invitation_mailer() -> Result<Arc<dyn AuthMailer>, Response> {
    if let Ok(mailer) = laravel::resolve::<dyn AuthMailer>().await {
        let mailer: Arc<dyn AuthMailer> = mailer.into();
        return Ok(mailer);
    }
    if let Ok(mailer) = laravel::resolve::<Arc<dyn AuthMailer>>().await {
        let mailer: Arc<dyn AuthMailer> = (*mailer).clone();
        return Ok(mailer);
    }

    let mail = laravel::config().mail.clone();
    let mut config = AuthMailConfig::new(
        AuthMailDriver::Custom(mail.default.clone()),
        mail.from.email().to_owned(),
    );
    if let Some(name) = mail.from.name() {
        config = config.with_from_name(name);
    }
    let mailer = LaravelAuthMailer::new(config).map_err(|_| {
        error_json(
            StatusCode::INTERNAL_SERVER_ERROR,
            "mail configuration is invalid",
        )
    })?;
    Ok(Arc::new(mailer))
}

async fn resolve_member_user_id(
    account_id: AccountId,
    target: Uuid,
) -> Result<Option<UserId>, Response> {
    let account_uuid = account_id.as_uuid();
    let found = with_tenant_tx(account_id, async move |tx| -> laravel::Result<Option<Uuid>> {
        if let Some(user_id) = db::query!(
            tx,
            "SELECT user_id FROM account_memberships
             WHERE account_id = {account_uuid} AND id = {target}"
        )
        .scalar::<Uuid>()
        .await?
        {
            return Ok(Some(user_id));
        }
        db::query!(
            tx,
            "SELECT user_id FROM account_memberships
             WHERE account_id = {account_uuid} AND user_id = {target}"
        )
        .scalar::<Uuid>()
        .await
    })
    .await
    .map_err(|_| error_json(StatusCode::INTERNAL_SERVER_ERROR, "internal tenancy error"))?;
    Ok(found.map(UserId::from_uuid))
}

fn error_json(status: StatusCode, message: &'static str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

fn tenancy_error_response(error: &TenancyServiceError) -> Response {
    let (status, message) = map_tenancy_error_status(error);
    error_json(status, message)
}

fn map_tenancy_error_status(error: &TenancyServiceError) -> (StatusCode, &'static str) {
    match error {
        TenancyServiceError::OrganizationsNotAllowed { .. } => {
            (StatusCode::FORBIDDEN, "organizations are not allowed")
        }
        TenancyServiceError::InvitationsNotAllowed { .. } => {
            (StatusCode::FORBIDDEN, "invitations are not allowed")
        }
        TenancyServiceError::PermissionDenied { .. }
        | TenancyServiceError::NotAMember { .. } => (StatusCode::FORBIDDEN, "forbidden"),
        TenancyServiceError::PrivilegeEscalation { .. } => (
            StatusCode::FORBIDDEN,
            "cannot assign a role with permissions you do not hold",
        ),
        TenancyServiceError::InvitationEmailMismatch => (
            StatusCode::FORBIDDEN,
            "invitation email does not match the authenticated user",
        ),
        TenancyServiceError::InvalidInput(_) => {
            (StatusCode::UNPROCESSABLE_ENTITY, "invalid input")
        }
        TenancyServiceError::InvalidAccountSlug(_) => {
            (StatusCode::UNPROCESSABLE_ENTITY, "invalid account slug")
        }
        TenancyServiceError::InvalidRoleSlug(_) => {
            (StatusCode::UNPROCESSABLE_ENTITY, "invalid role slug")
        }
        TenancyServiceError::UnknownRole(_) => {
            (StatusCode::UNPROCESSABLE_ENTITY, "unknown role")
        }
        TenancyServiceError::CannotDeletePersonalAccount => (
            StatusCode::UNPROCESSABLE_ENTITY,
            "personal accounts cannot be deleted",
        ),
        TenancyServiceError::InvitationsRequireOrganization => (
            StatusCode::UNPROCESSABLE_ENTITY,
            "invitations require an organization account",
        ),
        TenancyServiceError::InvitationInvalid => (
            StatusCode::UNPROCESSABLE_ENTITY,
            "invitation is invalid, expired, or already accepted",
        ),
        TenancyServiceError::AccountNotFound => (StatusCode::NOT_FOUND, "account not found"),
        TenancyServiceError::UserNotFound => (StatusCode::NOT_FOUND, "user not found"),
        TenancyServiceError::AlreadyMember => (StatusCode::CONFLICT, "already a member"),
        TenancyServiceError::LastOwnerProtected => (
            StatusCode::CONFLICT,
            "account must retain at least one owner",
        ),
        TenancyServiceError::Mail(_) => (StatusCode::BAD_GATEWAY, "mail delivery failed"),
        TenancyServiceError::Rbac(_) => {
            (StatusCode::INTERNAL_SERVER_ERROR, "internal tenancy error")
        }
        TenancyServiceError::Database(message) => {
            if message.contains("duplicate key")
                || message.contains("23505")
                || message.contains("unique constraint")
            {
                (StatusCode::CONFLICT, "resource already exists")
            } else {
                (StatusCode::INTERNAL_SERVER_ERROR, "internal tenancy error")
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Input parsing and validation helpers
// ---------------------------------------------------------------------------

fn parse_body_map(request: &Request) -> Result<Map<String, Value>, Response> {
    request
        .parse::<Map<String, Value>>()
        .map_err(|_| error_json(StatusCode::BAD_REQUEST, "invalid request body"))
}

fn first_value<'a>(input: &'a Map<String, Value>, keys: &[&str]) -> Option<&'a Value> {
    keys.iter()
        .find_map(|key| input.get(*key))
        .filter(|value| !value.is_null())
}

fn optional_non_empty(input: &Map<String, Value>, keys: &[&str]) -> Option<String> {
    first_value(input, keys)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
}

fn required_non_empty(
    input: &Map<String, Value>,
    keys: &[&str],
    message: &'static str,
) -> Result<String, Response> {
    optional_non_empty(input, keys)
        .ok_or_else(|| error_json(StatusCode::UNPROCESSABLE_ENTITY, message))
}

fn required_account_id(
    input: &Map<String, Value>,
    keys: &[&str],
    message: &'static str,
) -> Result<AccountId, Response> {
    let raw = required_non_empty(input, keys, message)?;
    AccountId::parse(&raw)
        .map_err(|_| error_json(StatusCode::UNPROCESSABLE_ENTITY, message))
}

fn organization_slug_from_name(name: &str) -> String {
    let mut slug = String::new();
    for character in name.trim().to_ascii_lowercase().chars() {
        if character.is_ascii_alphanumeric() {
            slug.push(character);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    if slug.len() > 63 {
        slug.truncate(63);
        while slug.ends_with('-') {
            slug.pop();
        }
    }
    if slug.is_empty() {
        slug.push_str("organization");
    }
    slug
}

fn parse_account_header(raw: Option<&str>) -> Result<Option<AccountId>, StatusCode> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(StatusCode::BAD_REQUEST);
    }
    AccountId::parse(trimmed)
        .map(Some)
        .map_err(|_| StatusCode::BAD_REQUEST)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kit_core::tenancy::AccountMode;

    #[test]
    fn error_status_mapping_is_fail_closed() {
        let cases = [
            (
                TenancyServiceError::OrganizationsNotAllowed {
                    mode: AccountMode::PersonalOnly,
                },
                StatusCode::FORBIDDEN,
            ),
            (
                TenancyServiceError::PermissionDenied {
                    permission: PERM_ACCOUNT_READ.to_owned(),
                },
                StatusCode::FORBIDDEN,
            ),
            (
                TenancyServiceError::NotAMember {
                    account_id: AccountId::new(),
                    user_id: UserId::new(),
                },
                StatusCode::FORBIDDEN,
            ),
            (
                TenancyServiceError::PrivilegeEscalation {
                    role: "owner".to_owned(),
                },
                StatusCode::FORBIDDEN,
            ),
            (TenancyServiceError::InvitationEmailMismatch, StatusCode::FORBIDDEN),
            (
                TenancyServiceError::InvitationsRequireOrganization,
                StatusCode::UNPROCESSABLE_ENTITY,
            ),
            (
                TenancyServiceError::CannotDeletePersonalAccount,
                StatusCode::UNPROCESSABLE_ENTITY,
            ),
            (TenancyServiceError::InvitationInvalid, StatusCode::UNPROCESSABLE_ENTITY),
            (TenancyServiceError::InvalidInput("x".to_owned()), StatusCode::UNPROCESSABLE_ENTITY),
            (TenancyServiceError::InvalidAccountSlug("x".to_owned()), StatusCode::UNPROCESSABLE_ENTITY),
            (TenancyServiceError::InvalidRoleSlug("x".to_owned()), StatusCode::UNPROCESSABLE_ENTITY),
            (TenancyServiceError::UnknownRole("x".to_owned()), StatusCode::UNPROCESSABLE_ENTITY),
            (TenancyServiceError::AccountNotFound, StatusCode::NOT_FOUND),
            (TenancyServiceError::UserNotFound, StatusCode::NOT_FOUND),
            (TenancyServiceError::AlreadyMember, StatusCode::CONFLICT),
            (TenancyServiceError::LastOwnerProtected, StatusCode::CONFLICT),
            (
                TenancyServiceError::Database("duplicate key value violates unique constraint".to_owned()),
                StatusCode::CONFLICT,
            ),
            (
                TenancyServiceError::Database("connection refused".to_owned()),
                StatusCode::INTERNAL_SERVER_ERROR,
            ),
        ];
        for (error, expected) in cases {
            let (status, _) = map_tenancy_error_status(&error);
            assert_eq!(status, expected, "error: {error:?}");
        }
    }

    #[test]
    fn organization_slug_derivation_is_valid_and_bounded() {
        assert_eq!(organization_slug_from_name("Acme Corp"), "acme-corp");
        assert_eq!(organization_slug_from_name("  --Acme!!  "), "acme");
        assert_eq!(organization_slug_from_name("!!!"), "organization");
        let long = organization_slug_from_name(&"a".repeat(100));
        assert_eq!(long.len(), 63);
        assert!(crate::config::validate_account_slug(&long).is_ok());
    }

    fn test_request(headers: &[(&str, &str)]) -> Request {
        let mut builder = http::Request::builder()
            .method("POST")
            .uri("/account/switch");
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        let request = builder
            .body(laravel::axum::body::Body::empty())
            .expect("valid request");
        Request::from_http(request)
    }

    #[test]
    fn is_inertia_request_detects_x_inertia_header() {
        assert!(is_inertia_request(&test_request(&[("x-inertia", "true")])));
        assert!(!is_inertia_request(&test_request(&[])));
    }

    #[test]
    fn inertia_redirect_is_see_other_with_location() {
        let response = inertia_redirect("/dashboard");
        assert_eq!(response.status(), StatusCode::SEE_OTHER);
        assert_eq!(
            response
                .headers()
                .get(http::header::LOCATION)
                .and_then(|value| value.to_str().ok()),
            Some("/dashboard")
        );
    }

    #[test]
    fn safe_referer_path_accepts_relative_and_same_origin() {
        let request = test_request(&[("host", "app.test")]);
        assert_eq!(safe_referer_path(&request, "/dashboard"), "/dashboard");
        let with_relative =
            test_request(&[("host", "app.test"), ("referer", "/settings?tab=members")]);
        assert_eq!(
            safe_referer_path(&with_relative, "/dashboard"),
            "/settings?tab=members"
        );
        let with_same_origin = test_request(&[
            ("host", "app.test"),
            ("referer", "http://app.test/organizations/members?page=2"),
        ]);
        assert_eq!(
            safe_referer_path(&with_same_origin, "/dashboard"),
            "/organizations/members?page=2"
        );
    }

    #[test]
    fn safe_referer_path_rejects_open_redirects() {
        let request = test_request(&[("host", "app.test")]);
        for referer in [
            "https://evil.test/foo",
            "//evil.test/foo",
            "http://evil.test/foo",
            "/\\evil.test/foo",
            "javascript:alert(1)",
            "",
        ] {
            let hostile = test_request(&[("host", "app.test"), ("referer", referer)]);
            assert_eq!(
                safe_referer_path(&hostile, "/dashboard"),
                "/dashboard",
                "referer {referer:?} must fall back"
            );
        }
        assert_eq!(safe_referer_path(&request, "/dashboard"), "/dashboard");
    }

    #[test]
    fn parse_account_header_rejects_blank_and_malformed_values() {
        assert_eq!(parse_account_header(None), Ok(None));
        let valid = AccountId::new();
        assert_eq!(
            parse_account_header(Some(&format!(" {valid} "))),
            Ok(Some(valid))
        );
        for invalid in ["", "   ", "not-a-uuid"] {
            assert_eq!(
                parse_account_header(Some(invalid)),
                Err(StatusCode::BAD_REQUEST),
                "expected 400 for header {invalid:?}"
            );
        }
    }
}
