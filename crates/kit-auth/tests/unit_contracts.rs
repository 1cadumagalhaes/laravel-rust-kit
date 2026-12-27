//! Contract tests for the Wave A auth foundation: config validation, redacted
//! debug output, identifiers, actor context, TypeScript exports, permissions,
//! HTTP error mapping, and mail configuration.

use std::collections::BTreeSet;

use kit_auth::{
    AUTH_MODULE_ID, AUTH_TYPE_FILES, AuthConfig, AuthError, AuthMailSettings, AuthServiceProvider,
    AuthUser, MagicLinkConfig, PasskeyConfig, PasskeyId, SocialAuthConfig, TotpConfig,
    audit_actions, auth_permissions, configure_auth_mail, export_auth_types, hmac_sha256,
    normalize_email, parse_app_key,
};
use kit_core::{IsoDateTime, LocaleContext, UserId};
use kit_mail_smtp::SmtpConfig;
use laravel::auth::{Authenticatable, MustVerifyEmail, RememberToken};
use laravel::hash::PasswordHash;

fn valid_passkey() -> PasskeyConfig {
    PasskeyConfig {
        rp_id: "example.com".to_owned(),
        rp_name: "Example".to_owned(),
        allowed_origins: vec!["https://example.com".to_owned()],
        timeout_ms: 60_000,
        allow_insecure_localhost: false,
    }
}

fn valid_config() -> AuthConfig {
    AuthConfig {
        passkey: valid_passkey(),
        ..AuthConfig::default()
    }
}

#[test]
fn auth_config_defaults_and_validation() {
    let defaults = AuthConfig::default();
    assert!(defaults.email_password);
    assert!(defaults.social_login);
    assert!(defaults.magic_links);
    assert!(defaults.passkeys);
    assert!(defaults.totp_mfa);
    assert!(defaults.email_verification);
    assert!(defaults.password_reset);
    assert!(defaults.session_management);
    assert_eq!(defaults.route_prefix, "");
    assert_eq!(defaults.home_redirect, "/dashboard");
    assert_eq!(defaults.login_rate_limit_per_min, 5);
    assert!(defaults.registration_enabled);
    assert!(defaults.can_register());

    assert_eq!(defaults.passkey.timeout_ms, 60_000);
    assert!(!defaults.passkey.allow_insecure_localhost);
    assert_eq!(defaults.magic_link.token_ttl_secs, 900);
    assert_eq!(defaults.magic_link.signed_url_ttl_secs, 960);
    assert_eq!(defaults.magic_link.ip_rate_limit_per_min, 10);
    assert_eq!(defaults.magic_link.email_rate_limit_per_min, 5);
    assert_eq!(defaults.totp.issuer, "Laravel Rust Kit");
    assert_eq!(defaults.totp.secret_length, 32);
    assert_eq!(defaults.totp.window, 1);
    assert_eq!(defaults.totp.recovery_code_count, 8);
    assert_eq!(
        defaults.social.enabled_providers,
        vec!["google", "github", "microsoft"]
    );
    assert!(defaults.social.allow_verified_email_auto_link);

    // Passkeys default to enabled without relying party settings: fail closed.
    assert!(matches!(
        defaults.validate(),
        Err(AuthError::InvalidConfig(_))
    ));
    assert!(valid_config().validate().is_ok());

    // Disabling passkeys skips passkey validation.
    let no_passkeys = AuthConfig::default().with_passkeys(false);
    assert!(no_passkeys.validate().is_ok());

    // Builder helpers.
    let built = AuthConfig::default()
        .with_email_password(false)
        .with_registration_enabled(false)
        .with_social_login(false)
        .with_magic_links(false)
        .with_passkeys(false)
        .with_totp_mfa(false)
        .with_email_verification(false)
        .with_password_reset(false)
        .with_session_management(false)
        .with_route_prefix("/auth")
        .with_home_redirect("/home")
        .with_login_rate_limit_per_min(3)
        .with_passkey(valid_passkey())
        .with_magic_link(MagicLinkConfig::default())
        .with_totp(TotpConfig::default())
        .with_social(SocialAuthConfig::default());
    assert!(!built.email_password);
    assert!(!built.registration_enabled);
    assert!(!built.social_login);
    assert!(!built.magic_links);
    assert!(!built.passkeys);
    assert!(!built.totp_mfa);
    assert!(!built.email_verification);
    assert!(!built.password_reset);
    assert!(!built.session_management);
    assert_eq!(built.route_prefix, "/auth");
    assert_eq!(built.home_redirect, "/home");
    assert_eq!(built.login_rate_limit_per_min, 3);
    assert!(built.validate().is_ok());

    // Zero login rate limit is always rejected.
    assert!(matches!(
        valid_config()
            .with_login_rate_limit_per_min(0)
            .validate(),
        Err(AuthError::InvalidConfig(_))
    ));

    // Non-canonical route prefixes are rejected so route registration,
    // redirects, and OAuth `redirect_uri` cannot diverge.
    for bad in ["auth", "/auth/", "/auth /v1", "/auth?x=1", "/auth#frag"] {
        assert!(
            matches!(
                valid_config().with_route_prefix(bad).validate(),
                Err(AuthError::InvalidConfig(_))
            ),
            "expected `{bad}` to fail validation"
        );
    }
}

#[test]
fn registration_toggle_gates_public_capabilities() {
    // Default: registration open, and the public surface mirrors the flags.
    let open = valid_config();
    assert!(open.registration_enabled);
    assert!(open.can_register());
    let public = open.public_config();
    assert!(public.registration_enabled);
    assert!(public.can_register);
    assert_eq!(public.can_login, open.email_password);
    assert_eq!(public.can_reset_password, open.password_reset);
    assert_eq!(public.can_magic_link, open.magic_links);
    assert_eq!(public.can_passkey, open.passkeys);

    // Both builders close registration.
    let closed = valid_config().registration_enabled(false);
    assert!(!closed.registration_enabled);
    assert!(!closed.can_register());
    assert!(!closed.public_config().can_register);
    assert!(!closed.public_config().registration_enabled);
    let delegated = valid_config().with_registration_enabled(false);
    assert!(!delegated.registration_enabled);
    assert_eq!(delegated, valid_config().registration_enabled(false));

    // Re-opening through the builder restores the capability.
    assert!(delegated.registration_enabled(true).can_register());

    // Email + password auth off closes registration even when the toggle is on.
    let no_password = valid_config().with_email_password(false);
    assert!(no_password.registration_enabled);
    assert!(!no_password.can_register());
    assert!(!no_password.public_config().can_register);
    assert!(!no_password.public_config().can_login);

    // `AUTH_REGISTRATION_ENABLED` parsing: absent and blank stay open, a boolean
    // is honoured, and a typo is a hard configuration error.
    let env = |pairs: &[(&str, &str)]| -> laravel::config::Env { pairs.iter().copied().collect() };
    assert!(
        AuthConfig::registration_enabled_from_env(&env(&[])).expect("absent keeps registration open")
    );
    for blank in ["", "   ", "\t\n"] {
        assert!(
            AuthConfig::registration_enabled_from_env(&env(&[(
                "AUTH_REGISTRATION_ENABLED",
                blank
            )]))
            .expect("blank keeps registration open"),
            "`{blank}` must fall back to open"
        );
    }
    assert!(
        AuthConfig::registration_enabled_from_env(&env(&[("AUTH_REGISTRATION_ENABLED", "true")]))
            .expect("true parses")
    );
    assert!(
        !AuthConfig::registration_enabled_from_env(&env(&[(
            "AUTH_REGISTRATION_ENABLED",
            "false"
        )]))
        .expect("false parses")
    );
    assert!(matches!(
        AuthConfig::registration_enabled_from_env(&env(&[(
            "AUTH_REGISTRATION_ENABLED",
            "maybe"
        )])),
        Err(AuthError::InvalidConfig(message))
            if message == "invalid boolean value for AUTH_REGISTRATION_ENABLED"
    ));
}

#[test]
fn auth_service_provider_from_env_reads_registration_toggle() {
    use laravel::config::Config;
    use laravel::foundation::ServiceProvider;

    let env: laravel::config::Env = [("AUTH_REGISTRATION_ENABLED", "false")]
        .into_iter()
        .collect();
    let provider = AuthServiceProvider::from_env();
    let mut config = Config::from_env(&env);
    provider.config(&mut config, &env);
    let resolved = config.get::<AuthConfig>().expect("auth config section");
    assert!(!resolved.registration_enabled);
    assert!(!resolved.can_register());

    // An invalid value is a hard error that fails `boot` instead of silently
    // choosing a side.
    let bad_env: laravel::config::Env = [("AUTH_REGISTRATION_ENABLED", "nope")]
        .into_iter()
        .collect();
    let bad_provider = AuthServiceProvider::from_env();
    let mut bad_config = Config::from_env(&bad_env);
    bad_provider.config(&mut bad_config, &bad_env);
    let resolved = bad_config
        .get::<AuthConfig>()
        .expect("auth config section");
    assert!(resolved.registration_enabled, "the fallback config stays open");
}

#[test]
fn passkey_config_validation_rules() {
    let base = valid_passkey();
    assert!(base.validate().is_ok());

    // Wildcard rp_id.
    let mut config = base.clone();
    config.rp_id = "*.example.com".to_owned();
    assert!(config.validate().is_err());

    // Empty rp_id and whitespace-only rp_id.
    config.rp_id = "   ".to_owned();
    assert!(config.validate().is_err());
    config.rp_id = String::new();
    assert!(config.validate().is_err());

    // Wildcard origin.
    let mut config = base.clone();
    config.allowed_origins = vec!["https://*.example.com".to_owned()];
    assert!(config.validate().is_err());

    // Empty origins.
    let mut config = base.clone();
    config.allowed_origins.clear();
    assert!(config.validate().is_err());

    // HTTP non-localhost is rejected.
    let mut config = base.clone();
    config.allowed_origins = vec!["http://example.com".to_owned()];
    assert!(config.validate().is_err());

    // Path, query, and fragment are rejected.
    for origin in [
        "https://example.com/app",
        "https://example.com/?a=1",
        "https://example.com/#section",
    ] {
        let mut config = base.clone();
        config.allowed_origins = vec![origin.to_owned()];
        assert!(config.validate().is_err(), "{origin} should be rejected");
    }

    // Malformed URL.
    let mut config = base.clone();
    config.allowed_origins = vec!["not a url".to_owned()];
    assert!(config.validate().is_err());

    // Non-http(s) scheme.
    let mut config = base.clone();
    config.allowed_origins = vec!["ftp://example.com".to_owned()];
    assert!(config.validate().is_err());

    // Zero timeout.
    let mut config = base.clone();
    config.timeout_ms = 0;
    assert!(config.validate().is_err());

    // Local HTTP is accepted only when allow_insecure_localhost is true and rp_id matches.
    for host in ["http://127.0.0.1:8080", "http://localhost:3000", "http://[::1]:5173"] {
        let mut config = base.clone();
        config.rp_id = "localhost".to_owned();
        config.allowed_origins = vec![host.to_owned()];
        config.allow_insecure_localhost = false;
        assert!(config.validate().is_err(), "{host} must require opt-in");
        config.allow_insecure_localhost = true;
        assert!(config.validate().is_ok(), "{host} should be allowed");
    }

    // Mismatched rp_id vs origin is rejected (including subdomains of a different host,
    // suffix traps, and loopback origins when rp_id is not localhost).
    let mut mismatch = base.clone();
    mismatch.rp_id = "other.example".to_owned();
    mismatch.allowed_origins = vec!["https://app.example".to_owned()];
    assert!(mismatch.validate().is_err());

    let mut suffix_trap = base.clone();
    suffix_trap.rp_id = "example.com".to_owned();
    suffix_trap.allowed_origins = vec!["https://notexample.com".to_owned()];
    assert!(suffix_trap.validate().is_err());

    let mut loopback_mismatch = base.clone();
    loopback_mismatch.rp_id = "other.example".to_owned();
    loopback_mismatch.allowed_origins = vec!["http://localhost:3000".to_owned()];
    loopback_mismatch.allow_insecure_localhost = true;
    assert!(loopback_mismatch.validate().is_err());

    // Exact match, subdomain match, case-insensitive, and trailing-dot match succeed.
    let mut subdomain = base.clone();
    subdomain.rp_id = "Example.COM.".to_owned();
    subdomain.allowed_origins = vec![
        "https://example.com".to_owned(),
        "https://auth.example.com".to_owned(),
    ];
    assert!(subdomain.validate().is_ok());

    // allow_insecure_localhost does not allow remote HTTP.
    let mut config = base;
    config.allowed_origins = vec!["http://example.com".to_owned()];
    config.allow_insecure_localhost = true;
    assert!(config.validate().is_err());
}

#[test]
fn totp_and_magic_link_config_validation() {
    assert!(TotpConfig::default().validate().is_ok());

    let too_short = TotpConfig {
        secret_length: 25,
        ..TotpConfig::default()
    };
    assert!(matches!(
        too_short.validate(),
        Err(AuthError::InvalidConfig(_))
    ));
    assert!(
        TotpConfig {
            secret_length: 26,
            ..TotpConfig::default()
        }
        .validate()
        .is_ok()
    );
    assert!(
        TotpConfig {
            issuer: "   ".to_owned(),
            ..TotpConfig::default()
        }
        .validate()
        .is_err()
    );
    assert!(
        TotpConfig {
            recovery_code_count: 0,
            ..TotpConfig::default()
        }
        .validate()
        .is_err()
    );

    assert!(MagicLinkConfig::default().validate().is_ok());
    assert!(
        MagicLinkConfig {
            token_ttl_secs: 0,
            ..MagicLinkConfig::default()
        }
        .validate()
        .is_err()
    );
    assert!(
        MagicLinkConfig {
            token_ttl_secs: 900,
            signed_url_ttl_secs: 899,
            ..MagicLinkConfig::default()
        }
        .validate()
        .is_err()
    );
    assert!(
        MagicLinkConfig {
            token_ttl_secs: 900,
            signed_url_ttl_secs: 900,
            ..MagicLinkConfig::default()
        }
        .validate()
        .is_ok()
    );
    assert!(
        MagicLinkConfig {
            ip_rate_limit_per_min: 0,
            ..MagicLinkConfig::default()
        }
        .validate()
        .is_err()
    );
    assert!(
        MagicLinkConfig {
            email_rate_limit_per_min: 0,
            ..MagicLinkConfig::default()
        }
        .validate()
        .is_err()
    );

    // Disabled features are not validated.
    let config = AuthConfig::default()
        .with_passkeys(false)
        .with_totp_mfa(false)
        .with_magic_links(false)
        .with_totp(TotpConfig {
            secret_length: 1,
            ..TotpConfig::default()
        })
        .with_magic_link(MagicLinkConfig {
            token_ttl_secs: 0,
            ..MagicLinkConfig::default()
        });
    assert!(config.validate().is_ok());
}

#[test]
fn auth_user_debug_redacts_secrets() {
    let user = AuthUser {
        id: UserId::new(),
        name: "Ada".to_owned(),
        email: "ada@example.test".to_owned(),
        password_hash: Some(PasswordHash(
            "$argon2id$v=19$m=65536,t=3,p=4$super-secret-hash".to_owned(),
        )),
        remember_token: Some(RememberToken("remember-me-secret-token".to_owned())),
        email_verified_at: Some(IsoDateTime::now()),
        two_factor_secret: Some("JBSWY3DPEHPK3PXP".to_owned()),
        two_factor_confirmed_at: None,
        locale: "en".to_owned(),
        timezone: "UTC".to_owned(),
        is_platform_admin: false,
        anonymized_at: None,
    };
    let debug = format!("{user:?}");
    assert!(debug.contains("[redacted]"));
    assert!(!debug.contains("super-secret-hash"));
    assert!(!debug.contains("remember-me-secret-token"));
    assert!(!debug.contains("JBSWY3DPEHPK3PXP"));
}

#[test]
fn auth_mail_settings_debug_redacts_secrets() {
    let smtp = SmtpConfig::new("smtp.example.test", 587)
        .credentials("mailer", "smtp-secret-password");
    let settings = AuthMailSettings::smtp("auth@example.test", smtp);
    let debug = format!("{settings:?}");
    assert!(debug.contains("[redacted]"));
    assert!(!debug.contains("smtp-secret-password"));

    let resend = AuthMailSettings::resend("auth@example.test", "re_super_secret_api_key");
    let debug = format!("{resend:?}");
    assert!(debug.contains("[redacted]"));
    assert!(!debug.contains("re_super_secret_api_key"));
}

#[test]
fn app_key_and_hmac_helpers_work_without_app_state() {
    // Raw key material.
    let raw = parse_app_key("plain-key-material").expect("raw key");
    assert_eq!(raw, b"plain-key-material");

    // Laravel `base64:` keys decode standard Base64.
    let decoded = parse_app_key("base64:c2VjcmV0LWtleS1tYXRlcmlhbA==").expect("base64 key");
    assert_eq!(decoded, b"secret-key-material");

    // Empty and malformed keys fail closed.
    assert!(matches!(parse_app_key(""), Err(AuthError::InvalidConfig(_))));
    assert!(matches!(
        parse_app_key("base64:!!!not-base64!!!"),
        Err(AuthError::InvalidConfig(_))
    ));

    // HMAC-SHA256 known vector (RFC 4231-style input).
    let digest = hmac_sha256(b"key", b"The quick brown fox jumps over the lazy dog")
        .expect("hmac");
    assert_eq!(
        hex::encode(digest),
        "f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8"
    );

    assert_eq!(normalize_email("  Ada@Example.TEST "), "ada@example.test");
}

#[test]
fn passkey_id_uuidv7_parse_and_serde_roundtrip() {
    let id = PasskeyId::new();
    assert_eq!(id.as_uuid().get_version_num(), 7);
    assert_eq!(id, PasskeyId::from_uuid(id.as_uuid()));

    let parsed = PasskeyId::parse(&id.to_string()).expect("valid uuid");
    assert_eq!(parsed, id);
    assert_eq!(id.to_string().parse::<PasskeyId>().expect("fromstr"), id);

    let json = serde_json::to_string(&id).expect("serialize");
    assert_eq!(json, format!("\"{id}\""));
    let back: PasskeyId = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(back, id);
}

#[test]
fn auth_user_actor_context_preserves_identity() {
    let id = UserId::new();
    assert_eq!(id.as_uuid().get_version_num(), 7);
    let verified_at = IsoDateTime::now();
    let user = AuthUser {
        id,
        name: "Ada Lovelace".to_owned(),
        email: "ada@example.test".to_owned(),
        password_hash: None,
        remember_token: None,
        email_verified_at: Some(verified_at),
        two_factor_secret: Some("SECRET".to_owned()),
        two_factor_confirmed_at: Some(verified_at),
        locale: "pt-BR".to_owned(),
        timezone: "America/Sao_Paulo".to_owned(),
        is_platform_admin: true,
        anonymized_at: None,
    };

    let actor = user.to_actor_context();
    assert_eq!(actor.user_id, Some(id));
    assert_eq!(actor.name, "Ada Lovelace");
    assert_eq!(actor.email, "ada@example.test");
    assert_eq!(actor.email_verified_at, Some(verified_at));
    assert!(actor.is_platform_admin);
    assert_eq!(
        actor.locale,
        LocaleContext::new("pt-BR", "en", "America/Sao_Paulo")
    );
    assert!(actor.is_authenticated());

    assert!(user.has_confirmed_totp());
    assert_eq!(user.auth_id(), id);
    assert!(user.auth_password().is_none());
    assert!(user.remember_token().is_none());
    assert!(user.has_verified_email());
    assert_eq!(user.email_for_verification(), "ada@example.test");

    let unverified = AuthUser {
        email_verified_at: None,
        is_platform_admin: false,
        two_factor_confirmed_at: None,
        ..user
    };
    assert!(!unverified.has_verified_email());
    assert!(!unverified.has_confirmed_totp());
    let actor = unverified.to_actor_context();
    assert!(!actor.is_platform_admin);
    assert!(actor.email_verified_at.is_none());
}

#[test]
fn auth_error_status_codes_and_public_messages() {
    let cases = [
        (AuthError::DisabledFeature, http::StatusCode::FORBIDDEN),
        (
            AuthError::InvalidConfig("missing key".to_owned()),
            http::StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (AuthError::InvalidCredentials, http::StatusCode::UNAUTHORIZED),
        (AuthError::Unauthenticated, http::StatusCode::UNAUTHORIZED),
        (AuthError::Forbidden, http::StatusCode::FORBIDDEN),
        (AuthError::NotFound, http::StatusCode::NOT_FOUND),
        (AuthError::Conflict, http::StatusCode::CONFLICT),
        (AuthError::InvalidToken, http::StatusCode::BAD_REQUEST),
        (AuthError::ExpiredToken, http::StatusCode::BAD_REQUEST),
        (AuthError::RateLimited, http::StatusCode::TOO_MANY_REQUESTS),
        (AuthError::MfaRequired, http::StatusCode::UNAUTHORIZED),
        (
            AuthError::InvalidMfaCode,
            http::StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (AuthError::InvalidPasskey, http::StatusCode::BAD_REQUEST),
        (
            AuthError::PasskeyOriginMismatch,
            http::StatusCode::BAD_REQUEST,
        ),
        (
            AuthError::PasskeyCounterRegression,
            http::StatusCode::BAD_REQUEST,
        ),
        (AuthError::EmailAlreadyTaken, http::StatusCode::CONFLICT),
        (AuthError::UnsafeSocialLink, http::StatusCode::CONFLICT),
        (
            AuthError::Validation("email is required".to_owned()),
            http::StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            AuthError::Mail("smtp secret".to_owned()),
            http::StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            AuthError::Crypto("key leak".to_owned()),
            http::StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            AuthError::Database("connection string".to_owned()),
            http::StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            AuthError::Internal("panic detail".to_owned()),
            http::StatusCode::INTERNAL_SERVER_ERROR,
        ),
    ];
    for (error, status) in cases {
        assert_eq!(error.status_code(), status, "status for {error:?}");
    }

    // Public messages never leak internal details.
    for error in [
        AuthError::InvalidConfig("APP_KEY=secret".to_owned()),
        AuthError::Mail("password=hunter2".to_owned()),
        AuthError::Crypto("raw key bytes".to_owned()),
        AuthError::Database("postgres://user:pass@host".to_owned()),
        AuthError::Internal("stack trace".to_owned()),
    ] {
        let message = error.public_message();
        assert_eq!(message, "authentication service error");
    }
    assert_eq!(
        AuthError::Validation("email is required".to_owned()).public_message(),
        "email is required"
    );

    let laravel_error: laravel::Error = AuthError::Forbidden.into_laravel();
    assert_eq!(
        laravel_error.status(),
        http::StatusCode::FORBIDDEN,
        "laravel error keeps the HTTP status"
    );
}

#[test]
fn permissions_and_audit_actions_cover_the_contract() {
    let permissions = auth_permissions();
    assert_eq!(permissions.len(), 5);
    let keys: BTreeSet<&str> = permissions
        .iter()
        .map(|permission| permission.key.as_str())
        .collect();
    assert_eq!(
        keys,
        BTreeSet::from([
            "auth.sessions.manage",
            "auth.passkeys.manage",
            "auth.mfa.manage",
            "auth.profile.update",
            "auth.social.manage",
        ])
    );
    for permission in &permissions {
        assert_eq!(permission.module_id, "auth");
        assert_eq!(permission.module_id, AUTH_MODULE_ID);
        assert!(!permission.description.is_empty());
    }
    assert_eq!(kit_auth::AUTH_MODULE_VERSION, "0.1.0");

    let actions = [
        audit_actions::LOGIN,
        audit_actions::LOGOUT,
        audit_actions::LOGIN_FAILED,
        audit_actions::REGISTER,
        audit_actions::EMAIL_VERIFIED,
        audit_actions::PASSWORD_RESET_REQUESTED,
        audit_actions::PASSWORD_RESET_COMPLETED,
        audit_actions::PASSWORD_UPDATED,
        audit_actions::MFA_ENABLED,
        audit_actions::MFA_CONFIRMED,
        audit_actions::MFA_DISABLED,
        audit_actions::MFA_VERIFIED,
        audit_actions::MFA_FAILED,
        audit_actions::MFA_RECOVERY_CODE_USED,
        audit_actions::MFA_RECOVERY_CODES_REGENERATED,
        audit_actions::PASSKEY_REGISTERED,
        audit_actions::PASSKEY_AUTHENTICATED,
        audit_actions::PASSKEY_FAILED,
        audit_actions::PASSKEY_DELETED,
        audit_actions::MAGIC_LINK_REQUESTED,
        audit_actions::MAGIC_LINK_CONSUMED,
        audit_actions::SOCIAL_LOGIN,
        audit_actions::SOCIAL_LINKED,
        audit_actions::SESSION_REVOKED,
        audit_actions::SESSIONS_OTHERS_REVOKED,
    ];
    assert_eq!(actions.len(), 25);
    let unique: BTreeSet<&str> = actions.iter().copied().collect();
    assert_eq!(unique.len(), actions.len());
    for action in actions {
        assert!(action.starts_with("auth."), "{action}");
    }
}

#[test]
fn export_auth_types_is_deterministic_and_self_contained() {
    let first_dir = tempfile::tempdir().expect("tempdir");
    let second_dir = tempfile::tempdir().expect("tempdir");

    let files = export_auth_types(first_dir.path()).expect("export");
    let mut expected: Vec<String> = AUTH_TYPE_FILES.iter().map(|f| (*f).to_owned()).collect();
    expected.push("auth.ts".to_owned());
    expected.sort();
    assert_eq!(files, expected);
    assert_eq!(files.len(), 11);

    // Second export produces byte-identical files.
    export_auth_types(second_dir.path()).expect("export again");
    for file in &files {
        let first = std::fs::read(first_dir.path().join(file)).expect("read first");
        let second = std::fs::read(second_dir.path().join(file)).expect("read second");
        assert_eq!(first, second, "{file} differs between exports");
    }

    // Barrel is alphabetical, header-marked, and extensionless.
    let barrel = std::fs::read_to_string(first_dir.path().join("auth.ts")).expect("barrel");
    assert!(barrel.starts_with("// @generated by kit-auth — DO NOT EDIT MANUALLY.\n\n"));
    let mut names: Vec<&str> = AUTH_TYPE_FILES
        .iter()
        .map(|file| file.strip_suffix(".ts").expect("ts suffix"))
        .collect();
    names.sort_unstable();
    let expected_barrel = format!(
        "// @generated by kit-auth — DO NOT EDIT MANUALLY.\n\n{}",
        names
            .iter()
            .map(|name| format!("export type {{ {name} }} from './{name}';\n"))
            .collect::<String>()
    );
    assert_eq!(barrel, expected_barrel);
    assert!(!barrel.contains(".ts'"));
    assert!(!barrel.contains(".js'"));
    assert!(!first_dir.path().join("index.ts").exists());

    // Type files contain no bigint and only import types that exist locally.
    let type_names: BTreeSet<&str> = names.iter().copied().collect();
    for file in AUTH_TYPE_FILES {
        let content =
            std::fs::read_to_string(first_dir.path().join(file)).expect("read generated type");
        assert!(!content.contains("bigint"), "{file} contains bigint");
        assert!(content.contains("export type"), "{file} missing export type");
        assert!(
            !content.contains("kit-core") && !content.contains("kit_core"),
            "{file} references kit-core"
        );
        for line in content.lines() {
            let line = line.trim();
            if let Some(rest) = line.strip_prefix("import type {") {
                let (imports, from) = rest.split_once("} from").expect("import shape");
                let target = from
                    .trim()
                    .trim_end_matches(';')
                    .trim_matches(|c| c == '\'' || c == '"');
                let target = target.strip_prefix("./").unwrap_or(target);
                let target = target.strip_suffix(".ts").unwrap_or(target);
                assert!(
                    type_names.contains(target),
                    "{file} imports missing local type {target}"
                );
                for name in imports.split(',') {
                    let name = name.trim();
                    assert!(
                        type_names.contains(name),
                        "{file} imports unknown name {name}"
                    );
                }
            } else if line.starts_with("import ") {
                panic!("{file} has a non-`import type` import: {line}");
            }
        }
    }

    // Props type filenames match the exported files list.
    let login = std::fs::read_to_string(first_dir.path().join("LoginPageProps.ts")).unwrap();
    assert!(login.contains("status: string | null"));
    assert!(login.contains("socialProviders: Array<SocialProviderDto>"));
    let passkey = std::fs::read_to_string(first_dir.path().join("PasskeyDto.ts")).unwrap();
    assert!(passkey.contains("id: string"));
    assert!(passkey.contains("signCount: number"));
    let public_config =
        std::fs::read_to_string(first_dir.path().join("AuthPublicConfigDto.ts")).unwrap();
    assert!(public_config.contains("export type AuthPublicConfigDto"));
    for field in [
        "registrationEnabled: boolean",
        "canRegister: boolean",
        "canLogin: boolean",
        "canResetPassword: boolean",
        "canMagicLink: boolean",
        "canPasskey: boolean",
    ] {
        assert!(
            public_config.contains(field),
            "AuthPublicConfigDto.ts is missing `{field}`: {public_config}"
        );
    }
    let magic_mode =
        std::fs::read_to_string(first_dir.path().join("MagicLinkPageMode.ts")).unwrap();
    assert!(magic_mode.contains("\"request\""));
    assert!(magic_mode.contains("\"confirm\""));
    // InertiaPage component names stay stable.
    assert_eq!(
        <kit_auth::LoginPageProps as kit_core::InertiaPage>::COMPONENT,
        "Auth/Login"
    );
    assert_eq!(
        <kit_auth::RegisterPageProps as kit_core::InertiaPage>::COMPONENT,
        "Auth/Register"
    );
    assert_eq!(
        <kit_auth::MagicLinkPageProps as kit_core::InertiaPage>::COMPONENT,
        "Auth/MagicLink"
    );
    assert_eq!(
        <kit_auth::MfaChallengePageProps as kit_core::InertiaPage>::COMPONENT,
        "Auth/MfaChallenge"
    );
    assert_eq!(
        <kit_auth::SecuritySettingsPageProps as kit_core::InertiaPage>::COMPONENT,
        "Settings/Security"
    );
}

#[test]
fn export_auth_types_coexists_with_core_types_in_shared_directory() {
    let shared_dir = tempfile::tempdir().expect("tempdir");
    let core_files = kit_core::export_core_types(shared_dir.path()).expect("core export");
    let core_index_before =
        std::fs::read_to_string(shared_dir.path().join("index.ts")).expect("core barrel");

    let auth_files = export_auth_types(shared_dir.path()).expect("auth export");
    let auth_barrel_before =
        std::fs::read_to_string(shared_dir.path().join("auth.ts")).expect("auth barrel");
    let auth_file_contents: Vec<(String, Vec<u8>)> = auth_files
        .iter()
        .map(|file| {
            (
                file.clone(),
                std::fs::read(shared_dir.path().join(file)).expect("read auth file"),
            )
        })
        .collect();

    // The auth barrel has its own header and never replaces the core barrel.
    let index = std::fs::read_to_string(shared_dir.path().join("index.ts")).expect("core barrel");
    assert_eq!(index, core_index_before);
    assert!(index.starts_with("// @generated by kit-core — DO NOT EDIT MANUALLY.\n"));
    assert!(auth_barrel_before.starts_with("// @generated by kit-auth — DO NOT EDIT MANUALLY.\n"));

    // Re-exporting core must not clobber the auth barrel or auth type files.
    kit_core::export_core_types(shared_dir.path()).expect("core re-export");
    assert_eq!(
        std::fs::read_to_string(shared_dir.path().join("index.ts")).expect("core barrel"),
        core_index_before
    );
    assert_eq!(
        std::fs::read_to_string(shared_dir.path().join("auth.ts")).expect("auth barrel"),
        auth_barrel_before
    );
    for (file, contents) in &auth_file_contents {
        assert_eq!(
            std::fs::read(shared_dir.path().join(file)).expect("read auth file"),
            *contents,
            "core export clobbered {file}"
        );
    }

    // Re-exporting auth is idempotent and leaves the core output in place.
    let auth_again = export_auth_types(shared_dir.path()).expect("auth re-export");
    assert_eq!(auth_again, auth_files);
    assert_eq!(
        std::fs::read_to_string(shared_dir.path().join("index.ts")).expect("core barrel"),
        core_index_before
    );
    for file in &core_files {
        assert!(shared_dir.path().join(file).exists(), "missing core file: {file}");
    }
    assert!(core_files.iter().any(|file| file == "index.ts"));
    assert!(!auth_files.iter().any(|file| file == "index.ts"));
    assert!(auth_files.iter().any(|file| file == "auth.ts"));
}

#[tokio::test]
async fn configure_auth_mail_log_driver() {
    let mut config = laravel::config::Config::from_env(&laravel::config::Env::default());
    let settings = AuthMailSettings::log("auth@example.test").with_from_name("Kit Auth");
    configure_auth_mail(&mut config, &settings).expect("configure log mail");
    assert_eq!(config.mail.default, "log");
    assert!(config.mail.mailers.contains_key("log"));
    assert_eq!(config.mail.from.email(), "auth@example.test");
    assert_eq!(config.mail.from.name(), Some("Kit Auth"));
}

#[tokio::test]
async fn configure_auth_mail_smtp_driver_applies_dmarc_sender() {
    let mut config = laravel::config::Config::from_env(&laravel::config::Env::default());
    let smtp = SmtpConfig::new("smtp.example.test", 587)
        .credentials("mailer", "smtp-secret")
        .from("dmarc@example.test", "DMARC Sender");
    let settings = AuthMailSettings::smtp("fallback@example.test", smtp).with_from_name("Ignored");
    configure_auth_mail(&mut config, &settings).expect("configure smtp mail");

    assert_eq!(config.mail.default, kit_mail_smtp::SMTP_DRIVER_NAME);
    assert_eq!(config.mail.default, "smtp");
    assert!(config.mail.mailers.contains_key("smtp"));
    assert_eq!(
        config.mail.mailers.get("smtp").map(|mailer| mailer.driver()),
        Some("smtp")
    );
    // DMARC alignment: apply_default_from replaces the fallback sender.
    assert_eq!(config.mail.from.email(), "dmarc@example.test");
    assert_eq!(config.mail.from.name(), Some("DMARC Sender"));
}

#[tokio::test]
async fn configure_auth_mail_resend_and_ses_drivers() {
    let mut config = laravel::config::Config::from_env(&laravel::config::Env::default());
    let resend = AuthMailSettings::resend("auth@example.test", "re_test_key");
    configure_auth_mail(&mut config, &resend).expect("configure resend mail");
    assert_eq!(config.mail.default, "resend");
    assert_eq!(
        config.mail.mailers.get("resend").map(|mailer| mailer.driver()),
        Some("resend")
    );
    assert_eq!(config.mail.from.email(), "auth@example.test");

    let mut config = laravel::config::Config::from_env(&laravel::config::Env::default());
    let ses = AuthMailSettings::ses("auth@example.test", "us-east-1");
    configure_auth_mail(&mut config, &ses).expect("configure ses mail");
    assert_eq!(config.mail.default, "ses");
    assert_eq!(
        config.mail.mailers.get("ses").map(|mailer| mailer.driver()),
        Some("ses")
    );
    assert_eq!(config.mail.from.email(), "auth@example.test");

    // Missing driver credentials fail validation.
    let missing_resend = AuthMailSettings {
        resend_api_key: None,
        ..AuthMailSettings::resend("auth@example.test", "re_test_key")
    };
    assert!(matches!(
        configure_auth_mail(&mut config, &missing_resend),
        Err(AuthError::InvalidConfig(_))
    ));
    let missing_smtp = AuthMailSettings {
        smtp: None,
        ..AuthMailSettings::smtp(
            "auth@example.test",
            SmtpConfig::new("smtp.example.test", 587),
        )
    };
    assert!(matches!(
        configure_auth_mail(&mut config, &missing_smtp),
        Err(AuthError::InvalidConfig(_))
    ));
}

#[tokio::test]
async fn provider_boot_fails_closed_for_unregistered_custom_mail_driver() {
    let settings = AuthMailSettings {
        mail: kit_core::AuthMailConfig::new(
            kit_core::AuthMailDriver::Custom("missing_mailer".to_owned()),
            "auth@example.test",
        ),
        smtp: None,
        resend_api_key: None,
        ses_region: None,
        postmark_token: None,
        postmark_message_stream: None,
        postmark_base_url: None,
        postmark_timeout_secs: None,
    };
    let provider = kit_auth::AuthServiceProvider::new()
        .with_config(valid_config())
        .with_mail_settings(settings)
        .ignore_migrations()
        .ignore_routes();
    let app = laravel::Application::configure()
        .replace_env(laravel::config::Env::default())
        .with_config(|config, _env| {
            config.app.key = Some("base64:MDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDA=".to_owned());
            config.app.url = "https://example.com".to_owned();
        })
        .with_providers(move |providers| {
            providers.add(provider);
        })
        .create();

    let err = app
        .boot()
        .await
        .expect_err("unregistered custom mailer must fail boot");
    assert!(
        err.to_string().contains("missing_mailer"),
        "expected missing mailer error, got: {err}"
    );
}
