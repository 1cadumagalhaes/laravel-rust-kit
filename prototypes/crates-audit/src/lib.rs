//! Compile-matrix and runtime smoke-test harness for ten ecosystem crates against
//! `laravel-rust = "=0.4.0"`.
//!
//! Every crate is an optional dependency behind its own Cargo feature, plus `pg` / `sqlite`
//! database feature switches and `combined-postgres` to unify all ten crates on one graph.
//! The modules below reference real public APIs (config sections, providers, models, helpers)
//! so a cell compiles only if the crate links against the pinned `laravel-rust = "=0.4.0"`.
//!
//! Cross-version checks live in `from_env_signature()` and `totp_code_result()`:
//! the function pointer types name `laravel::config::Env` and `laravel::Result` from this
//! crate's direct `laravel-rust = "=0.4.0"` dependency. If a package pulled a second,
//! semver-incompatible `laravel-rust`, those signatures would not type-check.

#![forbid(unsafe_code)]

/// Names of the target crates enabled in this build.
#[must_use]
pub fn enabled_audit_crates() -> Vec<&'static str> {
    #[allow(unused_mut)]
    let mut enabled = Vec::new();

    #[cfg(feature = "fortify")]
    enabled.push("laravel-fortify 0.7.0");
    #[cfg(feature = "passkey")]
    enabled.push("laravel-passkey 0.5.0");
    #[cfg(feature = "rust-fortify")]
    enabled.push("laravel-rust-fortify 0.4.0");
    #[cfg(feature = "permission")]
    enabled.push("spatie-laravel-permission 0.1.7");
    #[cfg(feature = "activitylog")]
    enabled.push("spatie-laravel-activitylog 0.2.6");
    #[cfg(feature = "package-tools")]
    enabled.push("spatie-laravel-package-tools 0.1.10");
    #[cfg(feature = "query-builder")]
    enabled.push("spatie-laravel-query-builder 0.1.3");
    #[cfg(feature = "cashier")]
    enabled.push("laravel-cashier 0.6.0");
    #[cfg(feature = "sanctum")]
    enabled.push("laravel-sanctum 0.4.1");
    #[cfg(feature = "mcp")]
    enabled.push("laravel-mcp 0.5.0");

    enabled
}

/// Baseline checks against `laravel-rust = "=0.4.0"` itself.
#[cfg(any(feature = "pg", feature = "sqlite"))]
pub mod baseline_surface {
    /// The compiled `laravel-rust` version.
    #[must_use]
    pub fn laravel_version() -> &'static str {
        laravel::VERSION
    }

    /// The default database connection name in the typed database config.
    #[must_use]
    pub fn database_default_name() -> String {
        laravel::config::database::Database::default().default
    }

    /// PostgreSQL-specific config type, compiled only with the `database-postgres` feature.
    #[cfg(feature = "pg")]
    #[must_use]
    pub fn postgres_default_port() -> u16 {
        laravel::config::database::PostgresOptions::default().port
    }

    /// SQLite-specific config type, compiled only with the `database-sqlite` feature.
    #[cfg(feature = "sqlite")]
    #[must_use]
    pub fn sqlite_default_foreign_keys() -> bool {
        laravel::config::database::SqliteOptions::default().foreign_keys
    }
}

/// `laravel-fortify 0.7.0` public surface.
#[cfg(feature = "fortify")]
pub mod fortify_surface {
    use laravel_fortify::{Feature, Features, Fortify, FortifyConfig, PasskeyOptions, TwoFactorOptions};

    /// Type identity: `FortifyConfig::from_env` takes this crate's `laravel-rust 0.4.0` `Env`.
    #[must_use]
    pub fn from_env_signature() -> fn(&laravel::config::Env) -> FortifyConfig {
        FortifyConfig::from_env
    }

    /// Every default feature name.
    #[must_use]
    pub fn default_feature_names() -> Vec<&'static str> {
        Feature::defaults().iter().map(Feature::name).collect()
    }

    /// Two-factor options built through the public builder.
    #[must_use]
    pub fn two_factor_options() -> TwoFactorOptions {
        TwoFactorOptions::new()
            .confirm(true)
            .confirm_password(true)
            .window(2)
            .secret_length(32)
    }

    /// Passkey options struct.
    #[must_use]
    pub fn passkey_options() -> PasskeyOptions {
        PasskeyOptions {
            confirm_password: Some(true),
        }
    }

    /// The `Features::*` string constants.
    #[must_use]
    pub fn feature_constants() -> [&'static str; 7] {
        [
            Features::REGISTRATION,
            Features::RESET_PASSWORDS,
            Features::EMAIL_VERIFICATION,
            Features::UPDATE_PROFILE_INFORMATION,
            Features::UPDATE_PASSWORDS,
            Features::TWO_FACTOR_AUTHENTICATION,
            Features::PASSKEYS,
        ]
    }

    /// Whether the default config enables registration.
    #[must_use]
    pub fn default_enables_registration() -> bool {
        Features::enabled_in(&FortifyConfig::default(), Features::REGISTRATION)
    }

    /// Fortify's password rule.
    #[must_use]
    pub fn password_rule_accepts(value: &str) -> bool {
        laravel_fortify::rules::Password::new()
            .length(10)
            .require_uppercase()
            .require_numeric()
            .require_special_character()
            .passes(value)
    }

    /// A public status constant.
    #[must_use]
    pub fn password_updated_status() -> &'static str {
        Fortify::PASSWORD_UPDATED
    }
}

/// `laravel-passkey 0.5.0` public surface.
#[cfg(feature = "passkey")]
pub mod passkey_surface {
    use laravel_passkey::{Aaguids, Passkey, Passkeys, PasskeysConfig};

    /// Type identity: `PasskeysConfig::from_env` takes this crate's `laravel-rust 0.4.0` `Env`.
    #[must_use]
    pub fn from_env_signature() -> fn(&laravel::config::Env) -> PasskeysConfig {
        PasskeysConfig::from_env
    }

    /// Validate defaults through public helpers without touching application context.
    #[must_use]
    pub fn config_summary() -> (u64, bool, String) {
        let mut config = PasskeysConfig::default();
        config.relying_party_id = Some("example.test".to_owned());
        config.allowed_origins = vec!["https://example.test".to_owned()];

        (
            config.timeout().unwrap_or(0),
            config.allowed_origins().is_ok(),
            config.relying_party_name(),
        )
    }

    /// AAGUID table and helper.
    #[must_use]
    pub fn aaguid_table_size() -> usize {
        Aaguids::all().len()
    }

    /// The unknown-authenticator sentinel.
    #[must_use]
    pub fn unknown_aaguid() -> &'static str {
        Aaguids::unknown()
    }

    /// `Passkeys<U>` defaults without any callbacks.
    #[must_use]
    pub fn passes_default_debug() -> String {
        format!("{:?}", Passkeys::<()>::default())
    }

    /// Compile-time proof `Passkey` implements `laravel-rust 0.4.0`'s `Model`.
    pub fn assert_passkey_model() {
        fn assert_model<M: laravel::model::Model>() {}
        assert_model::<Passkey>();
    }
}

/// `laravel-rust-fortify 0.4.0` public surface.
#[cfg(feature = "rust-fortify")]
pub mod rust_fortify_surface {
    use rust_fortify::{Feature, Totp, TwoFactorOptions, TwoFactorProvider, Views};

    /// Every feature name.
    #[must_use]
    pub fn feature_names() -> Vec<&'static str> {
        [
            Feature::Registration,
            Feature::ResetPasswords,
            Feature::EmailVerification,
            Feature::UpdateProfileInformation,
            Feature::UpdatePasswords,
            Feature::TwoFactorAuthentication,
            Feature::Passkeys,
        ]
        .into_iter()
        .map(Feature::name)
        .collect()
    }

    /// Default two-factor options.
    #[must_use]
    pub fn default_two_factor_options() -> TwoFactorOptions {
        TwoFactorOptions::new()
    }

    /// Configured two-factor options.
    #[must_use]
    pub fn configured_two_factor_options() -> TwoFactorOptions {
        TwoFactorOptions::new()
            .confirm(false)
            .confirm_password(false)
            .secret_length(32)
    }

    /// Type identity: `Totp::code` returns this crate's `laravel-rust 0.4.0` `Result`.
    #[must_use]
    pub fn totp_code_result() -> laravel::Result<String> {
        Totp::code("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ", 59)
    }

    /// TOTP provider: generate a base32 secret.
    #[must_use]
    pub fn generated_secret(length: usize) -> String {
        Totp::new()
            .window(1)
            .generate_secret_key(length)
            .expect("OS randomness is available")
    }

    /// TOTP provider: generate an `otpauth://` URL.
    #[must_use]
    pub fn qr_code_url(secret: &str) -> String {
        Totp::new().qr_code_url("Acme", "user@example.test", secret)
    }

    /// Fortify view builder with no pages.
    #[must_use]
    pub fn views_debug() -> String {
        format!("{:?}", Views::new())
    }
}

/// `spatie-laravel-permission 0.1.7` public surface.
#[cfg(feature = "permission")]
pub mod permission_surface {
    use spatie_permission::{
        Error, PermissionConfig, PermissionRegistrar, Role, Wildcard, WildcardPermission,
    };

    /// Type identity: `PermissionConfig::from_env` takes this crate's `laravel-rust 0.4.0` `Env`.
    #[must_use]
    pub fn from_env_signature() -> fn(&laravel::config::Env) -> PermissionConfig {
        PermissionConfig::from_env
    }

    /// Wildcard matcher behavior.
    #[must_use]
    pub fn wildcard_implies(assigned: &str, requested: &str) -> bool {
        WildcardPermission.implies(assigned, requested).unwrap_or(false)
    }

    /// Wildcard validator behavior.
    #[must_use]
    pub fn wildcard_valid(permission: &str) -> bool {
        WildcardPermission.validate(permission).is_ok()
    }

    /// Registrar rejects an empty default guard with the package's typed error.
    #[must_use]
    pub fn rejects_empty_default_guard() -> bool {
        let config = PermissionConfig {
            default_guard: String::new(),
            ..PermissionConfig::default()
        };
        let error = PermissionRegistrar::new(config).unwrap_err();
        matches!(error.downcast_ref::<Error>(), Some(Error::EmptyField("default guard")))
    }

    /// Default section summary.
    #[must_use]
    pub fn default_config_summary() -> (String, bool, String) {
        let config = PermissionConfig::default();
        (config.default_guard, config.teams, config.cache_key)
    }

    /// Compile-time proof `Role` implements `laravel-rust 0.4.0`'s `Model`.
    pub fn assert_role_model() {
        fn assert_model<M: laravel::model::Model>() {}
        assert_model::<Role>();
    }
}

/// `spatie-laravel-activitylog 0.2.6` public surface.
#[cfg(feature = "activitylog")]
pub mod activitylog_surface {
    use spatie_activitylog::{
        Activity, BufferConfig, Config, LogOptions, ModelRef, migrations, service_provider,
    };

    /// Type identity: package migrations are `laravel-rust 0.4.0`'s `db::Migrations`.
    #[must_use]
    pub fn migrations_type_identity() -> laravel::db::Migrations {
        migrations()
    }

    /// Default config values.
    #[must_use]
    pub fn config_defaults() -> (bool, u32, String, Option<String>) {
        let config = Config::default();
        (
            config.enabled,
            config.clean_after_days,
            config.table_name,
            config.default_log_name,
        )
    }

    /// Configurable buffer defaults.
    #[must_use]
    pub fn buffer_default_enabled() -> bool {
        BufferConfig::default().enabled
    }

    /// A configured `LogOptions`.
    #[must_use]
    pub fn configured_log_options() -> LogOptions {
        LogOptions {
            log_name: Some("audit".to_owned()),
            log_empty_changes: false,
            log_only_dirty: true,
            ..LogOptions::default()
        }
    }

    /// A polymorphic model reference.
    #[must_use]
    pub fn model_ref() -> ModelRef {
        ModelRef::new("user", 42)
    }

    /// The provider package debug output.
    #[must_use]
    pub fn provider_debug() -> String {
        format!("{:?}", service_provider())
    }

    /// Package error display.
    #[must_use]
    pub fn invalid_retention_message() -> String {
        spatie_activitylog::Error::InvalidRetention.to_string()
    }

    /// Compile-time proof `Activity` implements `laravel-rust 0.4.0`'s `Model`.
    pub fn assert_activity_model() {
        fn assert_model<M: laravel::model::Model>() {}
        assert_model::<Activity>();
    }
}

/// `spatie-laravel-package-tools 0.1.10` public surface.
#[cfg(feature = "package-tools")]
pub mod package_tools_surface {
    use spatie_package_tools::{InstallCommand, Package};

    /// A package definition and its debug output.
    #[must_use]
    pub fn package_debug() -> String {
        format!("{:?}", Package::<()>::new("audit"))
    }

    /// An install plan debug output.
    #[must_use]
    pub fn install_command_debug() -> String {
        format!("{:?}", InstallCommand::new("audit"))
    }

    /// Compile-time proof `Package<P>` implements `laravel-rust 0.4.0`'s `ServiceProvider`.
    pub fn assert_package_service_provider() {
        fn assert_provider<P: laravel::foundation::ServiceProvider>() {}
        assert_provider::<Package<()>>();
    }

    /// `Package::without_migrations` exists only with the package's `database` feature.
    #[cfg(any(feature = "pg", feature = "sqlite"))]
    #[must_use]
    pub fn without_migrations_debug() -> String {
        format!("{:?}", Package::<()>::new("audit").without_migrations())
    }
}

/// `spatie-laravel-query-builder 0.1.3` public surface.
#[cfg(feature = "query-builder")]
pub mod query_builder_surface {
    use spatie_query_builder::{
        AllowedFilter, AllowedInclude, AllowedSort, Config, FilterOperator, QueryBuilderRequest,
    };

    /// Type identity: `Config::from_env` takes this crate's `laravel-rust 0.4.0` `Env`.
    #[must_use]
    pub fn from_env_signature() -> fn(&laravel::config::Env) -> Config {
        Config::from_env
    }

    /// Type identity: package's re-exported `Builder` is this crate's `laravel::db::Builder`.
    pub fn builder_reexport_identity() {
        let _: Option<laravel::db::Builder<()>> = None::<spatie_query_builder::Builder<()>>;
    }

    /// Parse a request query and run the public request readers.
    #[must_use]
    pub fn parse_query(query: &str) -> (Option<String>, Vec<String>, Vec<String>, Vec<String>) {
        let config = Config::default();
        let request = QueryBuilderRequest::from_query(query).expect("query parses");
        let filters = request.filters(&config);
        let name = filters
            .get("name")
            .and_then(|value| value.as_str())
            .map(str::to_owned);

        (
            name,
            request.sorts(&config),
            request.includes(&config),
            request.appends(&config),
        )
    }

    /// Build the allowlist helper types.
    #[must_use]
    pub fn allowlist_debug() -> (String, String, String, FilterOperator) {
        let filter = AllowedFilter::<()>::exact("name").internal_name("users.name");
        let sort = AllowedSort::<()>::field("created_at")
            .descending()
            .internal_name("users.created_at");
        let include = AllowedInclude::<()>::callback("posts", Ok);

        (
            format!("{filter:?}"),
            format!("{sort:?}"),
            format!("{include:?}"),
            FilterOperator::Dynamic,
        )
    }

    /// Package provider debug output.
    #[must_use]
    pub fn provider_debug() -> String {
        format!("{:?}", spatie_query_builder::service_provider())
    }
}

/// `laravel-cashier 0.6.0` public surface.
#[cfg(feature = "cashier")]
pub mod cashier_surface {
    use laravel_cashier::{
        CashierConfig, DEFAULT_API_BASE, STRIPE_VERSION, VERSION, format_english, format_locale,
    };

    /// Type identity: `CashierConfig::from_env` takes this crate's `laravel-rust 0.4.0` `Env`.
    #[must_use]
    pub fn from_env_signature() -> fn(&laravel::config::Env) -> CashierConfig {
        CashierConfig::from_env
    }

    /// Config paths and feature-based flags.
    #[must_use]
    pub fn config_paths() -> (String, String, bool) {
        let mut config = CashierConfig::default();
        let webhook = config.webhook_path();
        let payment = config.payment_path("pi_123");
        config.ignore_routes();
        config.ignore_migrations();

        (webhook, payment, !config.registers_routes && !config.registers_migrations)
    }

    /// English money formatting.
    #[must_use]
    pub fn english_amount(amount: i64, currency: &str) -> String {
        format_english(amount, currency)
    }

    /// Locale money formatting (the dependency keeps Cashier's default `intl` feature).
    #[must_use]
    pub fn locale_amount(amount: i64, currency: &str, locale: &str) -> String {
        format_locale(amount, currency, locale)
    }

    /// Public constants.
    #[must_use]
    pub fn constants() -> (&'static str, &'static str, &'static str) {
        (VERSION, STRIPE_VERSION, DEFAULT_API_BASE)
    }

    /// Compile-time proof `Subscription` implements `laravel-rust 0.4.0`'s `Model`.
    pub fn assert_subscription_model() {
        fn assert_model<M: laravel::model::Model>() {}
        assert_model::<laravel_cashier::Subscription>();
    }
}

/// `laravel-sanctum 0.4.1` public surface.
#[cfg(feature = "sanctum")]
pub mod sanctum_surface {
    use laravel_sanctum::{
        AccessToken, HasAbilities, PersonalAccessToken, Sanctum, SanctumConfig, SanctumServiceProvider,
        TransientToken,
    };

    /// Type identity: `SanctumConfig::from_env` takes this crate's `laravel-rust 0.4.0` `Env`.
    #[must_use]
    pub fn from_env_signature() -> fn(&laravel::config::Env) -> SanctumConfig {
        SanctumConfig::from_env
    }

    /// Default section summary.
    #[must_use]
    pub fn config_defaults() -> (Vec<String>, bool, String, bool) {
        let config = SanctumConfig::default();
        (config.guard, config.routes, config.prefix, config.last_used_at)
    }

    /// Public constants and helpers that need no application context.
    #[must_use]
    pub fn constants() -> (&'static str, String) {
        (Sanctum::CURRENT_REQUEST_HOST, Sanctum::current_request_host())
    }

    /// Token ability behavior.
    #[must_use]
    pub fn transient_token_abilities() -> (bool, bool, bool) {
        let token = TransientToken;
        let access = AccessToken::from(token);

        (
            token.can("*"),
            token.cant("read"),
            access.is_transient() && access.personal().is_none(),
        )
    }

    /// Configure a `SanctumServiceProvider` through its public builder.
    #[must_use]
    pub fn provider_chain() -> SanctumServiceProvider {
        SanctumServiceProvider::new()
            .stateful_api()
            .ignore_migrations()
            .get_access_token_from_request_using(|request| {
                request.header("x-audit-token").map(str::to_owned)
            })
            .authenticate_access_tokens_using(|_token, valid| valid)
    }

    /// Compile-time proof `PersonalAccessToken` implements `laravel-rust 0.4.0`'s `Model`.
    pub fn assert_token_model() {
        fn assert_model<M: laravel::model::Model>() {}
        assert_model::<PersonalAccessToken>();
    }
}

/// `laravel-mcp 0.5.0` public surface.
#[cfg(feature = "mcp")]
pub mod mcp_surface {
    use laravel_mcp::schema::JsonSchema;
    use laravel_mcp::server::Server;
    use laravel_mcp::{ErrorCode, Mcp, McpConfig, McpServiceProvider, UriTemplate};

    /// Minimal server for registry/provider smoke tests.
    #[derive(Debug, Clone, Copy, Default)]
    pub struct AuditServer;

    impl Server for AuditServer {}

    /// Type identity: `McpConfig::from_env` takes this crate's `laravel-rust 0.4.0` `Env`.
    #[must_use]
    pub fn from_env_signature() -> fn(&laravel::config::Env) -> McpConfig {
        McpConfig::from_env
    }

    /// Default config values.
    #[must_use]
    pub fn config_defaults() -> (usize, usize, usize, usize) {
        let config = McpConfig::default();
        (
            config.allowed_origins.len(),
            config.tool_search_max_tool_calls,
            config.tool_search_max_output_bytes,
            config.clients.len(),
        )
    }

    /// Register one web and one local server in `Mcp`.
    #[must_use]
    pub fn registry_smoke() -> (String, Vec<String>, usize, bool, String) {
        let mut registry = Mcp::default();
        let server = registry.web("/mcp/audit/{tenant}", AuditServer);
        let uri = server.uri().to_owned();
        let params = server.parameter_names();
        registry.local("audit", AuditServer);
        let has_local = registry.get_local_server("audit").is_some();
        let debug = format!("{registry:?}");

        (uri, params, registry.servers().len(), has_local, debug)
    }

    /// `McpServiceProvider::routes` closure builds a registry.
    #[must_use]
    pub fn provider_registry_smoke() -> bool {
        let provider = McpServiceProvider::new().routes(|mcp| {
            mcp.local("routed", AuditServer);
        });
        provider.registry().get_local_server("routed").is_some()
    }

    /// Build a JSON Schema object with one required property.
    #[must_use]
    pub fn json_schema_required_count() -> usize {
        let schema = JsonSchema;
        let object = schema.object([(
            "location".to_owned(),
            schema.string().description("The city.").required(),
        )]);
        object.to_value()["required"]
            .as_array()
            .map_or(0, Vec::len)
    }

    /// Match a URI template through the public API.
    #[must_use]
    pub fn uri_template_match() -> Option<String> {
        let template = UriTemplate::new("file://users/{userId}/files/{fileId}");
        let variables = template.matches("file://users/7/files/report").ok().flatten()?;
        variables
            .get("userId")
            .and_then(|value| value.as_str())
            .map(str::to_owned)
    }

    /// A fixed JSON-RPC error code value.
    #[must_use]
    pub fn error_code() -> i64 {
        ErrorCode::InvalidRequest.value()
    }

    /// Compile-time proof `McpServiceProvider` implements `laravel-rust 0.4.0`'s `ServiceProvider`.
    pub fn assert_mcp_service_provider() {
        fn assert_provider<P: laravel::foundation::ServiceProvider>() {}
        assert_provider::<McpServiceProvider>();
    }
}

#[cfg(test)]
mod unit_tests {
    #[cfg(any(feature = "pg", feature = "sqlite"))]
    #[test]
    fn baseline_laravel_0_4_smoke() {
        assert_eq!(crate::baseline_surface::laravel_version(), "0.4.0");
        assert_eq!(crate::baseline_surface::database_default_name(), "postgres");
        #[cfg(feature = "pg")]
        assert_eq!(crate::baseline_surface::postgres_default_port(), 5432);
    }

    #[cfg(feature = "fortify")]
    #[test]
    fn fortify_surface_smoke() {
        assert_eq!(crate::fortify_surface::default_feature_names().len(), 7);
        assert!(crate::fortify_surface::default_enables_registration());
        let options = crate::fortify_surface::two_factor_options();
        assert!(options.confirm && options.confirm_password);
        assert_eq!(options.window, Some(2));
        assert_eq!(options.secret_length, 32);
        assert_eq!(crate::fortify_surface::passkey_options().confirm_password, Some(true));
        assert_eq!(crate::fortify_surface::feature_constants().len(), 7);
        assert!(crate::fortify_surface::password_rule_accepts("Abcdefg1!x"));
        assert_eq!(
            crate::fortify_surface::password_updated_status(),
            "password-updated"
        );
        let _ = crate::fortify_surface::from_env_signature();
    }

    #[cfg(feature = "passkey")]
    #[test]
    fn passkey_surface_smoke() {
        let (timeout, origins_ok, name) = crate::passkey_surface::config_summary();
        assert_eq!(timeout, 60_000);
        assert!(origins_ok);
        assert_eq!(name, "example.test");
        assert!(crate::passkey_surface::aaguid_table_size() > 0);
        assert_eq!(
            crate::passkey_surface::unknown_aaguid(),
            "00000000-0000-0000-0000-000000000000"
        );
        assert!(crate::passkey_surface::passes_default_debug().contains("authorize_login"));
        crate::passkey_surface::assert_passkey_model();
        let _ = crate::passkey_surface::from_env_signature();
    }

    #[cfg(feature = "rust-fortify")]
    #[test]
    fn rust_fortify_surface_smoke() {
        let names = crate::rust_fortify_surface::feature_names();
        assert_eq!(names.len(), 7);
        assert_eq!(names[0], "registration");
        assert_eq!(names[6], "passkeys");
        assert_eq!(
            crate::rust_fortify_surface::totp_code_result().expect("valid secret"),
            "287082"
        );
        assert_eq!(
            crate::rust_fortify_surface::generated_secret(16).len(),
            16
        );
        assert!(
            crate::rust_fortify_surface::qr_code_url("ABCDEFGHIJKLMNOP")
                .starts_with("otpauth://totp/")
        );
        assert!(crate::rust_fortify_surface::views_debug().contains("login: false"));
    }

    #[cfg(feature = "permission")]
    #[test]
    fn permission_surface_smoke() {
        assert!(crate::permission_surface::wildcard_implies("posts.*", "posts.edit"));
        assert!(!crate::permission_surface::wildcard_implies("posts.edit", "posts.view"));
        assert!(crate::permission_surface::wildcard_valid("posts.*"));
        assert!(!crate::permission_surface::wildcard_valid("posts..edit"));
        assert!(crate::permission_surface::rejects_empty_default_guard());
        assert_eq!(
            crate::permission_surface::default_config_summary(),
            ("web".to_owned(), false, "spatie.permission.names".to_owned())
        );
        crate::permission_surface::assert_role_model();
        let _ = crate::permission_surface::from_env_signature();
    }

    #[cfg(feature = "activitylog")]
    #[test]
    fn activitylog_surface_smoke() {
        let (enabled, days, table, log_name) = crate::activitylog_surface::config_defaults();
        assert!(enabled);
        assert_eq!(days, 365);
        assert_eq!(table, "activity_log");
        assert_eq!(log_name.as_deref(), Some("default"));
        assert!(!crate::activitylog_surface::buffer_default_enabled());
        let options = crate::activitylog_surface::configured_log_options();
        assert_eq!(options.log_name.as_deref(), Some("audit"));
        assert!(options.log_only_dirty && !options.log_empty_changes);
        let model_ref = crate::activitylog_surface::model_ref();
        assert_eq!((model_ref.kind.as_str(), model_ref.id.as_str()), ("user", "42"));
        assert!(crate::activitylog_surface::provider_debug().contains("activitylog"));
        assert_eq!(
            crate::activitylog_surface::invalid_retention_message(),
            "days must be a positive integer"
        );
        let _migrations = crate::activitylog_surface::migrations_type_identity();
        crate::activitylog_surface::assert_activity_model();
    }

    #[cfg(feature = "package-tools")]
    #[test]
    fn package_tools_surface_smoke() {
        assert!(crate::package_tools_surface::package_debug().contains("audit"));
        assert!(crate::package_tools_surface::install_command_debug().contains("audit"));
        crate::package_tools_surface::assert_package_service_provider();
        #[cfg(any(feature = "pg", feature = "sqlite"))]
        assert!(
            crate::package_tools_surface::without_migrations_debug().contains("audit")
        );
    }

    #[cfg(feature = "query-builder")]
    #[test]
    fn query_builder_surface_smoke() {
        let (name, sorts, includes, appends) = crate::query_builder_surface::parse_query(
            "filter[name]=Alice&sort=-created_at,id&include=posts&append=full_name",
        );
        assert_eq!(name.as_deref(), Some("Alice"));
        assert_eq!(sorts, vec!["-created_at".to_owned(), "id".to_owned()]);
        assert_eq!(includes, vec!["posts".to_owned()]);
        assert_eq!(appends, vec!["full_name".to_owned()]);
        let (filter, sort, include, operator) = crate::query_builder_surface::allowlist_debug();
        assert!(filter.contains("users.name"));
        assert!(sort.contains("users.created_at"));
        assert!(include.contains("posts"));
        assert_eq!(operator, spatie_query_builder::FilterOperator::Dynamic);
        crate::query_builder_surface::builder_reexport_identity();
        assert!(crate::query_builder_surface::provider_debug().contains("query-builder"));
        let _ = crate::query_builder_surface::from_env_signature();
    }

    #[cfg(feature = "cashier")]
    #[test]
    fn cashier_surface_smoke() {
        let (webhook, payment, disabled) = crate::cashier_surface::config_paths();
        assert_eq!(webhook, "/stripe/webhook");
        assert_eq!(payment, "/stripe/payment/pi_123");
        assert!(disabled);
        assert_eq!(crate::cashier_surface::english_amount(123_456, "usd"), "$1,234.56");
        assert_eq!(
            crate::cashier_surface::locale_amount(123_456, "eur", "de"),
            "1.234,56\u{a0}€"
        );
        assert_eq!(
            crate::cashier_surface::constants(),
            ("16.11.0", "2026-08-26.dahlia", "https://api.stripe.com")
        );
        crate::cashier_surface::assert_subscription_model();
        let _ = crate::cashier_surface::from_env_signature();
    }

    #[cfg(feature = "sanctum")]
    #[test]
    fn sanctum_surface_smoke() {
        let (guards, routes, prefix, last_used) = crate::sanctum_surface::config_defaults();
        assert_eq!(guards, vec!["web".to_owned()]);
        assert!(routes);
        assert_eq!(prefix, "sanctum");
        assert!(last_used);
        let (constant, request_host) = crate::sanctum_surface::constants();
        assert_eq!(constant, "__SANCTUM_CURRENT_REQUEST_HOST__");
        assert_eq!(request_host, format!(",{constant}"));
        assert_eq!(crate::sanctum_surface::transient_token_abilities(), (true, false, true));
        let _provider = crate::sanctum_surface::provider_chain();
        crate::sanctum_surface::assert_token_model();
        let _ = crate::sanctum_surface::from_env_signature();
    }

    #[cfg(feature = "mcp")]
    #[test]
    fn mcp_surface_smoke() {
        assert_eq!(crate::mcp_surface::config_defaults(), (0, 10, 65_536, 0));
        let (uri, params, count, has_local, debug) = crate::mcp_surface::registry_smoke();
        assert_eq!(uri, "/mcp/audit/{tenant}");
        assert_eq!(params, vec!["tenant".to_owned()]);
        assert_eq!(count, 2);
        assert!(has_local);
        assert!(debug.contains("mcp/audit/{tenant}"));
        assert!(crate::mcp_surface::provider_registry_smoke());
        assert_eq!(crate::mcp_surface::json_schema_required_count(), 1);
        assert_eq!(crate::mcp_surface::uri_template_match().as_deref(), Some("7"));
        assert_eq!(crate::mcp_surface::error_code(), -32600);
        crate::mcp_surface::assert_mcp_service_provider();
        let _ = crate::mcp_surface::from_env_signature();
    }
}
