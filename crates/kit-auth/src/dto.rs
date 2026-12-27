//! Inertia page props and TypeScript DTO contracts for the auth module.
//!
//! Every DTO serializes camelCase and exports to a deterministic `.ts` file.
//! [`export_auth_types`] writes the ten DTO modules plus `auth.ts` and keeps
//! `import type` targets confined to [`AUTH_TYPE_FILES`].

use std::fmt;
use std::fs;
use std::path::Path;
use std::str::FromStr;

use kit_core::{ExportError, InertiaPage, IsoDateTime};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;

/// A passkey identifier (UUIDv7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PasskeyId(pub Uuid);

// Hand-written rather than derived: `#[derive(TS)]` cannot parse
// `#[serde(transparent)]`, and a `#[ts(type = "string")]` derive costs a
// `ts-rs` parse warning.
impl TS for PasskeyId {
    type WithoutGenerics = Self;
    type OptionInnerType = Self;

    fn name(_: &ts_rs::Config) -> String {
        String::from("string")
    }

    fn inline(cfg: &ts_rs::Config) -> String {
        <Self as TS>::name(cfg)
    }
}

impl PasskeyId {
    /// Generate a fresh UUIDv7 passkey identifier.
    #[must_use]
    pub fn new() -> Self {
        Self(Uuid::now_v7())
    }

    /// Wrap an existing UUID.
    #[must_use]
    pub const fn from_uuid(value: Uuid) -> Self {
        Self(value)
    }

    /// The underlying UUID.
    #[must_use]
    pub const fn as_uuid(&self) -> Uuid {
        self.0
    }

    /// Parse a UUID string into a passkey identifier.
    ///
    /// # Errors
    ///
    /// Returns the `uuid` parse error when `value` is not a valid UUID.
    pub fn parse(value: &str) -> Result<Self, uuid::Error> {
        value.parse::<Uuid>().map(Self)
    }
}

impl Default for PasskeyId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for PasskeyId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for PasskeyId {
    type Err = uuid::Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl From<Uuid> for PasskeyId {
    fn from(value: Uuid) -> Self {
        Self(value)
    }
}

impl From<PasskeyId> for Uuid {
    fn from(value: PasskeyId) -> Self {
        value.0
    }
}

/// Public, brand-agnostic capability surface for auth frontends.
///
/// Unlike [`LoginPageProps`], this DTO carries no page component and no
/// per-request state, so it can be embedded in any page or API payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "AuthPublicConfigDto.ts")]
pub struct AuthPublicConfigDto {
    /// Whether the registration endpoint accepts new accounts.
    pub registration_enabled: bool,
    /// Whether a visitor may create an account right now.
    pub can_register: bool,
    /// Whether email + password login is available.
    pub can_login: bool,
    /// Whether the password reset flow is available.
    pub can_reset_password: bool,
    /// Whether magic-link login is available.
    pub can_magic_link: bool,
    /// Whether passkey login is available.
    pub can_passkey: bool,
}

/// A configured social login provider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "SocialProviderDto.ts")]
pub struct SocialProviderDto {
    /// Stable provider identifier, such as `google`.
    pub id: String,
    /// Human-readable provider label.
    pub label: String,
}

/// A registered passkey shown in security settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "PasskeyDto.ts")]
pub struct PasskeyDto {
    /// Passkey identifier.
    pub id: PasskeyId,
    /// User-assigned passkey name.
    pub name: String,
    /// Authenticator AAGUID.
    pub aaguid: String,
    /// WebAuthn signature counter (`u32` per spec, rendered as a JS number).
    pub sign_count: u32,
    /// Whether the credential is backup eligible.
    pub backup_eligible: bool,
    /// Whether the credential is currently backed up.
    pub backup_state: bool,
    /// When the passkey was last used.
    pub last_used_at: Option<IsoDateTime>,
    /// When the passkey was registered.
    pub created_at: IsoDateTime,
}

/// An active authentication session shown in security settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "SessionDto.ts")]
pub struct SessionDto {
    /// Session identifier.
    pub id: String,
    /// Client IP address recorded at login.
    pub ip_address: Option<String>,
    /// Client user agent recorded at login.
    pub user_agent: Option<String>,
    /// Last activity timestamp.
    pub last_activity: IsoDateTime,
    /// Whether this is the session making the current request.
    pub is_current: bool,
}

/// Display mode for the magic-link page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export_to = "MagicLinkPageMode.ts")]
pub enum MagicLinkPageMode {
    /// Ask for an e-mail address to send a link to.
    Request,
    /// Confirm a signed magic link before consuming it.
    Confirm,
}

/// Props for the login page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "LoginPageProps.ts")]
pub struct LoginPageProps {
    /// Whether registration is available.
    pub can_register: bool,
    /// Whether the password reset flow is available.
    pub can_reset_password: bool,
    /// Whether magic-link login is available.
    pub can_magic_link: bool,
    /// Whether passkey login is available.
    pub can_passkey: bool,
    /// Social providers enabled for login.
    pub social_providers: Vec<SocialProviderDto>,
    /// Optional status message.
    pub status: Option<String>,
}

impl InertiaPage for LoginPageProps {
    const COMPONENT: &'static str = "Auth/Login";
}

/// Props for the registration page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "RegisterPageProps.ts")]
pub struct RegisterPageProps {
    /// Whether e-mail verification is required after registration.
    pub email_verification_required: bool,
    /// Social providers enabled for registration.
    pub social_providers: Vec<SocialProviderDto>,
    /// Optional status message.
    pub status: Option<String>,
}

impl InertiaPage for RegisterPageProps {
    const COMPONENT: &'static str = "Auth/Register";
}

/// Props for the magic-link page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "MagicLinkPageProps.ts")]
pub struct MagicLinkPageProps {
    /// Whether the page requests a link or confirms one.
    pub mode: MagicLinkPageMode,
    /// Signed confirmation URL, present in confirm mode.
    pub confirm_url: Option<String>,
    /// CSRF token for the confirmation form.
    pub csrf_token: Option<String>,
    /// Optional status message.
    pub status: Option<String>,
}

impl InertiaPage for MagicLinkPageProps {
    const COMPONENT: &'static str = "Auth/MagicLink";
}

/// Props for the TOTP challenge page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "MfaChallengePageProps.ts")]
pub struct MfaChallengePageProps {
    /// Whether recovery codes can be submitted as an alternative.
    pub recovery_codes_enabled: bool,
    /// Optional status message.
    pub status: Option<String>,
}

impl InertiaPage for MfaChallengePageProps {
    const COMPONENT: &'static str = "Auth/MfaChallenge";
}

/// Props for the security settings page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "SecuritySettingsPageProps.ts")]
pub struct SecuritySettingsPageProps {
    /// Whether the user's e-mail address is verified.
    pub email_verified: bool,
    /// Whether TOTP enrollment started.
    pub totp_enabled: bool,
    /// Whether TOTP enrollment is confirmed.
    pub totp_confirmed: bool,
    /// Number of unused recovery codes remaining.
    pub recovery_codes_remaining: u32,
    /// Registered passkeys.
    pub passkeys: Vec<PasskeyDto>,
    /// Active sessions.
    pub sessions: Vec<SessionDto>,
    /// Social providers available to link.
    pub social_providers: Vec<SocialProviderDto>,
    /// Provider identifiers already linked to this user.
    pub linked_social_providers: Vec<String>,
    /// Optional status message.
    pub status: Option<String>,
}

impl InertiaPage for SecuritySettingsPageProps {
    const COMPONENT: &'static str = "Settings/Security";
}

/// The ten exported auth DTO type filenames, in alphabetical order.
pub const AUTH_TYPE_FILES: [&str; 10] = [
    "AuthPublicConfigDto.ts",
    "LoginPageProps.ts",
    "MagicLinkPageMode.ts",
    "MagicLinkPageProps.ts",
    "MfaChallengePageProps.ts",
    "PasskeyDto.ts",
    "RegisterPageProps.ts",
    "SecuritySettingsPageProps.ts",
    "SessionDto.ts",
    "SocialProviderDto.ts",
];

/// Names exported from the barrel, sorted alphabetically.
const AUTH_TYPE_NAMES: [&str; 10] = [
    "AuthPublicConfigDto",
    "LoginPageProps",
    "MagicLinkPageMode",
    "MagicLinkPageProps",
    "MfaChallengePageProps",
    "PasskeyDto",
    "RegisterPageProps",
    "SecuritySettingsPageProps",
    "SessionDto",
    "SocialProviderDto",
];

/// Export all auth DTOs and an `auth.ts` barrel into `out_dir`.
///
/// Returns the sorted list of written filenames (the ten DTO files plus
/// `auth.ts`).
///
/// # Errors
///
/// Returns [`ExportError`] when the directory cannot be created or a type
/// cannot be exported.
pub fn export_auth_types(out_dir: &Path) -> Result<Vec<String>, ExportError> {
    fs::create_dir_all(out_dir)?;
    let config = ts_rs::Config::new().with_out_dir(out_dir);
    AuthPublicConfigDto::export(&config)?;
    LoginPageProps::export(&config)?;
    MagicLinkPageMode::export(&config)?;
    MagicLinkPageProps::export(&config)?;
    MfaChallengePageProps::export(&config)?;
    PasskeyDto::export(&config)?;
    RegisterPageProps::export(&config)?;
    SecuritySettingsPageProps::export(&config)?;
    SessionDto::export(&config)?;
    SocialProviderDto::export(&config)?;

    let mut barrel = String::from("// @generated by kit-auth — DO NOT EDIT MANUALLY.\n\n");
    for name in AUTH_TYPE_NAMES {
        barrel.push_str(&format!("export type {{ {name} }} from './{name}';\n"));
    }
    fs::write(out_dir.join("auth.ts"), barrel)?;

    let mut files: Vec<String> = AUTH_TYPE_FILES
        .iter()
        .map(|file| (*file).to_owned())
        .collect();
    files.push("auth.ts".to_owned());
    files.sort();
    Ok(files)
}
