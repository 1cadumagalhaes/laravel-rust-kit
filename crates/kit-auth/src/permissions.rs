//! Permission keys, module identity, and audit action names for `kit-auth`.

use kit_core::PermissionDef;

/// Module identifier registered with the kit module registry.
pub const AUTH_MODULE_ID: &str = "auth";
/// Module version registered alongside [`AUTH_MODULE_ID`].
pub const AUTH_MODULE_VERSION: &str = "0.1.0";

/// Permission to list and revoke authentication sessions.
pub const PERMISSION_SESSIONS_MANAGE: &str = "auth.sessions.manage";
/// Permission to register and remove passkeys.
pub const PERMISSION_PASSKEYS_MANAGE: &str = "auth.passkeys.manage";
/// Permission to enable, confirm, and disable TOTP MFA.
pub const PERMISSION_MFA_MANAGE: &str = "auth.mfa.manage";
/// Permission to update the authenticated user's profile, e-mail, and password.
pub const PERMISSION_PROFILE_UPDATE: &str = "auth.profile.update";
/// Permission to link and unlink social login providers.
pub const PERMISSION_SOCIAL_MANAGE: &str = "auth.social.manage";

/// Every permission contributed by the auth module.
#[must_use]
pub fn auth_permissions() -> Vec<PermissionDef> {
    vec![
        PermissionDef::new(
            PERMISSION_SESSIONS_MANAGE,
            AUTH_MODULE_ID,
            "View and revoke authentication sessions",
        ),
        PermissionDef::new(
            PERMISSION_PASSKEYS_MANAGE,
            AUTH_MODULE_ID,
            "Register and remove passkeys",
        ),
        PermissionDef::new(
            PERMISSION_MFA_MANAGE,
            AUTH_MODULE_ID,
            "Enable, confirm, and disable TOTP multi-factor authentication",
        ),
        PermissionDef::new(
            PERMISSION_PROFILE_UPDATE,
            AUTH_MODULE_ID,
            "Update the authenticated user's profile, email, and password",
        ),
        PermissionDef::new(
            PERMISSION_SOCIAL_MANAGE,
            AUTH_MODULE_ID,
            "Link and unlink social login providers",
        ),
    ]
}

/// Stable audit action names emitted by auth flows.
pub mod audit_actions {
    /// Successful sign-in.
    pub const LOGIN: &str = "auth.login";
    /// Sign-out.
    pub const LOGOUT: &str = "auth.logout";
    /// Failed sign-in attempt.
    pub const LOGIN_FAILED: &str = "auth.login_failed";
    /// New account registration.
    pub const REGISTER: &str = "auth.register";
    /// E-mail address verified.
    pub const EMAIL_VERIFIED: &str = "auth.email_verified";
    /// Password reset link requested.
    pub const PASSWORD_RESET_REQUESTED: &str = "auth.password_reset_requested";
    /// Password reset completed.
    pub const PASSWORD_RESET_COMPLETED: &str = "auth.password_reset_completed";
    /// Password updated from settings.
    pub const PASSWORD_UPDATED: &str = "auth.password_updated";
    /// TOTP enrollment started.
    pub const MFA_ENABLED: &str = "auth.mfa_enabled";
    /// TOTP enrollment confirmed with a valid code.
    pub const MFA_CONFIRMED: &str = "auth.mfa_confirmed";
    /// TOTP disabled.
    pub const MFA_DISABLED: &str = "auth.mfa_disabled";
    /// TOTP or recovery code accepted during a challenge.
    pub const MFA_VERIFIED: &str = "auth.mfa_verified";
    /// TOTP or recovery code rejected.
    pub const MFA_FAILED: &str = "auth.mfa_failed";
    /// One-time recovery code consumed.
    pub const MFA_RECOVERY_CODE_USED: &str = "auth.mfa_recovery_code_used";
    /// Recovery codes regenerated.
    pub const MFA_RECOVERY_CODES_REGENERATED: &str = "auth.mfa_recovery_codes_regenerated";
    /// Passkey registered.
    pub const PASSKEY_REGISTERED: &str = "auth.passkey_registered";
    /// Passkey assertion accepted.
    pub const PASSKEY_AUTHENTICATED: &str = "auth.passkey_authenticated";
    /// Passkey ceremony failed.
    pub const PASSKEY_FAILED: &str = "auth.passkey_failed";
    /// Passkey removed.
    pub const PASSKEY_DELETED: &str = "auth.passkey_deleted";
    /// Magic sign-in link requested.
    pub const MAGIC_LINK_REQUESTED: &str = "auth.magic_link_requested";
    /// Magic sign-in link consumed.
    pub const MAGIC_LINK_CONSUMED: &str = "auth.magic_link_consumed";
    /// Successful social login.
    pub const SOCIAL_LOGIN: &str = "auth.social_login";
    /// Social identity linked to an existing account.
    pub const SOCIAL_LINKED: &str = "auth.social_linked";
    /// A single session revoked.
    pub const SESSION_REVOKED: &str = "auth.session_revoked";
    /// All other sessions revoked.
    pub const SESSIONS_OTHERS_REVOKED: &str = "auth.sessions_others_revoked";
}
