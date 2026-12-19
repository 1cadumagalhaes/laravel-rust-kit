//! The request actor: who is calling, and what the caller may do.
//!
//! The prototype authenticates from trusted request headers. A real application replaces
//! [`ActorContext::from_request`] with its session or token lookup; the permission check and the
//! props it produces stay the same.

use laravel::http::Request;

use crate::types::AuthUserProps;

/// Header carrying the actor identifier.
pub const ACTOR_ID_HEADER: &str = "x-actor-id";
/// Header carrying the actor's display name.
pub const ACTOR_NAME_HEADER: &str = "x-actor-name";
/// Header carrying the actor's e-mail address.
pub const ACTOR_EMAIL_HEADER: &str = "x-actor-email";
/// Header carrying a comma-separated permission list.
pub const ACTOR_PERMISSIONS_HEADER: &str = "x-actor-permissions";

/// The actor making the current request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActorContext {
    /// Actor identifier, `anon` for an unauthenticated request.
    pub id: String,
    /// Display name.
    pub name: String,
    /// E-mail address, empty when the actor has none.
    pub email: String,
    /// Permissions the actor holds.
    pub permissions: Vec<String>,
}

impl Default for ActorContext {
    fn default() -> Self {
        Self::anonymous()
    }
}

impl ActorContext {
    /// An actor with no identity and no permissions.
    #[must_use]
    pub fn anonymous() -> Self {
        Self {
            id: "anon".into(),
            name: "Anonymous".into(),
            email: String::new(),
            permissions: Vec::new(),
        }
    }

    /// Read the actor from the request headers.
    ///
    /// Missing headers fall back to the anonymous actor. `x-actor-permissions` is a
    /// comma-separated list; surrounding whitespace and empty entries are dropped.
    #[must_use]
    pub fn from_request(request: &Request) -> Self {
        let id = request
            .header(ACTOR_ID_HEADER)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("anon")
            .to_owned();

        let name = request
            .header(ACTOR_NAME_HEADER)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("Anonymous")
            .to_owned();

        let email = request
            .header(ACTOR_EMAIL_HEADER)
            .map(str::trim)
            .unwrap_or_default()
            .to_owned();

        let permissions = request
            .header(ACTOR_PERMISSIONS_HEADER)
            .into_iter()
            .flat_map(|value| value.split(','))
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToOwned::to_owned)
            .collect();

        Self {
            id,
            name,
            email,
            permissions,
        }
    }

    /// Whether the actor is anyone other than the anonymous default.
    #[must_use]
    pub fn is_authenticated(&self) -> bool {
        self.id != "anon" || !self.permissions.is_empty()
    }

    /// Whether the actor holds `permission`. The wildcard `*` grants every permission.
    #[must_use]
    pub fn has_permission(&self, permission: &str) -> bool {
        self.permissions
            .iter()
            .any(|held| held == permission || held == "*")
    }

    /// Require `permission`, aborting with `403 Forbidden` when the actor lacks it.
    ///
    /// # Errors
    ///
    /// Returns a `403` error when the actor lacks the permission.
    pub fn require_permission(&self, permission: &str) -> laravel::Result<()> {
        if self.has_permission(permission) {
            Ok(())
        } else {
            Err(laravel::abort(laravel::http::StatusCode::FORBIDDEN))
        }
    }

    /// The actor as shared Inertia props, or `None` for an anonymous request.
    #[must_use]
    pub fn to_auth_user_props(&self) -> Option<AuthUserProps> {
        self.is_authenticated().then(|| AuthUserProps {
            id: self.id.clone(),
            name: self.name.clone(),
            email: self.email.clone(),
            permissions: self.permissions.clone(),
        })
    }
}
