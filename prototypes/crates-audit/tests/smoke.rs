//! Integration smoke tests per crate feature.
//!
//! Each module is gated by its crate feature; `combined-postgres` turns all of them on in one
//! test binary, proving the crates share one `laravel-rust = "=0.4.0"` type graph.

#[cfg(feature = "pg")]
#[test]
fn baseline_postgres_driver_config_is_available() {
    use laravel::config::database::{Database, PostgresOptions};

    assert_eq!(laravel::VERSION, "0.4.0");
    assert_eq!(Database::default().default, "postgres");

    let options = PostgresOptions::default();
    assert_eq!(options.host, "localhost");
    assert_eq!(options.port, 5432);
    assert_eq!(options.username, "postgres");
}

#[cfg(feature = "sqlite")]
#[test]
fn baseline_sqlite_driver_config_is_available() {
    use laravel::config::database::SqliteOptions;

    assert_eq!(laravel::VERSION, "0.4.0");
    let options = SqliteOptions::default();
    assert!(options.in_memory);
    assert!(options.foreign_keys);
    assert_eq!(options.filename.to_string_lossy(), ":memory:");
}

#[cfg(feature = "fortify")]
mod fortify_smoke {
    use laravel_fortify::{Feature, Features, Fortify, FortifyConfig, TwoFactorOptions};

    #[test]
    fn features_and_options_work() {
        let config = FortifyConfig::default();

        assert_eq!(config.home, "/home");
        assert_eq!(config.guard, "web");
        assert!(Features::enabled_in(&config, Features::REGISTRATION));
        assert!(!Features::option_enabled_in(
            &config,
            Features::TWO_FACTOR_AUTHENTICATION,
            "confirm"
        ));

        let mut config = FortifyConfig {
            lowercase_usernames: true,
            features: vec![
                Feature::Registration,
                Feature::TwoFactorAuthentication(TwoFactorOptions::new().confirm(true).window(3)),
            ],
            ..FortifyConfig::default()
        };
        config.redirects.login = Some("/dashboard".to_owned());

        assert!(Features::enabled_in(&config, Features::REGISTRATION));
        assert!(!Features::enabled_in(&config, Features::PASSKEYS));
        assert!(Features::option_enabled_in(
            &config,
            Features::TWO_FACTOR_AUTHENTICATION,
            "confirm"
        ));
        assert_eq!(config.redirects.get("login"), Some("/dashboard"));
        assert_eq!(
            config.features[1],
            Feature::TwoFactorAuthentication(TwoFactorOptions::new().confirm(true).window(3))
        );
    }

    #[test]
    fn password_rule_and_status_constants() {
        let rule = laravel_fortify::rules::Password::new()
            .length(10)
            .require_uppercase()
            .require_numeric()
            .require_special_character();

        assert!(rule.passes("Abcdefg1!x"));
        assert!(!rule.passes("abcdefg1!x"));
        assert!(!rule.passes("Abcdefgh!x"));
        assert_eq!(
            rule.message(),
            "The :attribute must be at least 10 characters and contain at least one uppercase character, one number, and one special character."
        );
        assert_eq!(Fortify::PASSWORD_UPDATED, "password-updated");
        assert_eq!(Fortify::TWO_FACTOR_AUTHENTICATION_ENABLED, "two-factor-authentication-enabled");
        assert_eq!(crates_audit::fortify_surface::from_env_signature() as usize != 0, true);
    }
}

#[cfg(feature = "passkey")]
mod passkey_smoke {
    use laravel_passkey::{Aaguids, Passkey, Passkeys, PasskeysConfig};

    #[test]
    fn config_validation_and_helpers() {
        let mut config = PasskeysConfig::default();
        assert_eq!(config.timeout().expect("default timeout is positive"), 60_000);
        assert_eq!(config.guard, "web");
        assert_eq!(config.redirect, "/");

        config.timeout = 0;
        assert!(config.timeout().is_err());
        config.timeout = 30_000;

        config.relying_party_id = Some("example.test".to_owned());
        config.allowed_origins = vec!["https://example.test".to_owned()];
        assert_eq!(config.allowed_origins().expect("one origin"), vec!["https://example.test"]);

        config.allowed_origins = vec![String::new()];
        assert!(config.allowed_origins().is_err());

    }

    #[test]
    fn aaguids_and_provider_types() {
        assert!(Aaguids::all().len() > 0);
        assert_eq!(
            Aaguids::unknown(),
            "00000000-0000-0000-0000-000000000000"
        );
        assert!(Aaguids::label_for(Aaguids::unknown()).is_none());
        assert!(Aaguids::icon_for(Aaguids::unknown(), "light").is_ok());
        assert!(Aaguids::icon_for(Aaguids::unknown(), "ultraviolet").is_err());

        assert!(format!("{:?}", Passkeys::<()>::default()).contains("authorize_login"));
        crates_audit::passkey_surface::assert_passkey_model();
        fn assert_model<M: laravel::model::Model>() {}
        assert_model::<Passkey>();
        let _ = crates_audit::passkey_surface::from_env_signature();
    }
}

#[cfg(feature = "rust-fortify")]
mod rust_fortify_smoke {
    use rust_fortify::{Feature, Totp, TwoFactorOptions, TwoFactorProvider, Views};

    #[test]
    fn feature_names_and_options() {
        assert_eq!(Feature::Registration.name(), "registration");
        assert_eq!(Feature::Passkeys.to_string(), "passkeys");
        assert_eq!(Feature::TwoFactorAuthentication.name(), "two-factor-authentication");

        let defaults = TwoFactorOptions::new();
        assert!(defaults.confirm);
        assert!(defaults.confirm_password);
        assert_eq!(defaults.secret_length, 16);

        let configured = defaults.confirm(false).confirm_password(false).secret_length(32);
        assert!(!configured.confirm);
        assert!(!configured.confirm_password);
        assert_eq!(configured.secret_length, 32);
    }

    #[test]
    fn totp_provider_and_views() {
        assert_eq!(
            Totp::code("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ", 59).expect("valid base32"),
            "287082"
        );
        assert!(Totp::code("not base32!", 59).is_err());

        let totp = Totp::new().window(0);
        let secret = totp.generate_secret_key(24).expect("OS randomness");
        assert_eq!(secret.len(), 24);
        assert!(
            secret
                .chars()
                .all(|character| character.is_ascii_uppercase() || ('2'..='7').contains(&character))
        );

        let url = totp.qr_code_url("Acme", "user@example.test", &secret);
        assert!(url.starts_with("otpauth://totp/Acme:user%40example.test?secret="));
        assert!(url.contains("issuer=Acme"));

        let views = Views::new();
        let debug = format!("{views:?}");
        assert!(debug.contains("login: false"));
        assert!(debug.contains("two_factor_challenge: false"));
        let _ = crates_audit::rust_fortify_surface::totp_code_result().expect("valid base32");
    }
}

#[cfg(feature = "permission")]
mod permission_smoke {
    use spatie_permission::{
        Error, PermissionConfig, PermissionRegistrar, PermissionTo, PhpPermissionCache, Role, Wildcard,
        WildcardPermission, permission_to,
    };

    #[test]
    fn config_wildcard_and_registrar_validation() {
        let config = PermissionConfig::default();
        assert_eq!(config.default_guard, "web");
        assert!(!config.teams);
        assert_eq!(config.cache_key, "spatie.permission.names");

        assert!(WildcardPermission.implies("posts.*", "posts.edit").expect("wildcard"));
        assert!(!WildcardPermission.implies("posts.edit", "posts.view").expect("wildcard"));
        assert!(WildcardPermission.validate("posts.*").is_ok());
        assert!(WildcardPermission.validate("posts..edit").is_err());

        let error = PermissionRegistrar::new(PermissionConfig {
            default_guard: "   ".to_owned(),
            ..PermissionConfig::default()
        })
        .expect_err("blank guard is rejected");
        assert!(matches!(
            error.downcast_ref::<Error>(),
            Some(Error::EmptyField("default guard"))
        ));

        let teams = PermissionConfig {
            teams: true,
            ..PermissionConfig::default()
        };
        assert!(teams.teams);
        let _registrar = PermissionRegistrar::new(PermissionConfig {
            teams: true,
            ..PermissionConfig::default()
        });

        let ability = permission_to("edit posts").guard("web").team("7");
        assert!(format!("{ability:?}").contains("edit posts"));
        let _explicit: PermissionTo<'_, Role> = PermissionTo::new("view posts");
    }

    #[test]
    fn cache_helper_and_model_bound() {
        let cache = PhpPermissionCache::new()
            .key("custom.permission.cache")
            .store("redis")
            .prefix("app:");
        let debug = format!("{cache:?}");
        assert!(debug.contains("custom.permission.cache"));
        assert!(debug.contains("redis"));

        crates_audit::permission_surface::assert_role_model();
        let _ = crates_audit::permission_surface::from_env_signature();
    }
}

#[cfg(feature = "activitylog")]
mod activitylog_smoke {
    use spatie_activitylog::{
        Activity, BufferConfig, Config, LogOptions, ModelKey, ModelRef, service_provider,
    };

    #[test]
    fn config_log_options_and_identities() {
        let config = Config::default();
        assert!(config.enabled);
        assert_eq!(config.clean_after_days, 365);
        assert_eq!(config.table_name, "activity_log");
        assert_eq!(config.default_log_name.as_deref(), Some("default"));
        assert!(config.default_except_attributes.is_empty());
        assert!(!BufferConfig::default().enabled);

        let options = LogOptions {
            log_name: Some("audit".to_owned()),
            log_only_dirty: true,
            log_empty_changes: false,
            log_attributes: vec!["name".to_owned()],
            ..LogOptions::default()
        };
        assert_eq!(options.log_name.as_deref(), Some("audit"));
        assert!(options.log_only_dirty);
        assert!(!options.log_empty_changes);

        let subject = ModelRef::new("user", 42);
        assert_eq!(subject.kind, "user");
        assert_eq!(subject.id, "42");
        let key: ModelKey = "99".to_owned().into();
        assert_eq!(key.as_str(), "99");
        assert_eq!(key, "99");
        assert_eq!(String::from(key), "99");

        assert_eq!(
            spatie_activitylog::Error::InvalidRetention.to_string(),
            "days must be a positive integer"
        );

        let provider = service_provider();
        assert!(format!("{provider:?}").contains("activitylog"));
        let _migrations: laravel::db::Migrations =
            crates_audit::activitylog_surface::migrations_type_identity();
        crates_audit::activitylog_surface::assert_activity_model();
        fn assert_activity_model<M: laravel::model::Model>() {}
        assert_activity_model::<Activity>();
    }
}

#[cfg(feature = "package-tools")]
mod package_tools_smoke {
    use spatie_package_tools::{InstallCommand, Package};

    #[test]
    fn package_builder_and_provider_debug() {
        let package = Package::<()>::new("audit")
            .config_defaults(())
            .register(|_app| {});
        let debug = format!("{package:?}");
        assert!(debug.contains("audit"));
        assert!(debug.contains("Package"));

        #[cfg(any(feature = "pg", feature = "sqlite"))]
        {
            let without = Package::<()>::new("audit").without_migrations();
            assert!(format!("{without:?}").contains("audit"));
        }

        crates_audit::package_tools_surface::assert_package_service_provider();
    }

    #[test]
    fn install_command_builder() {
        let command = InstallCommand::new("audit")
            .step("first", |_console| Box::pin(async { Ok(()) }))
            .step("second", |_console| Box::pin(async { Ok(()) }));
        let debug = format!("{command:?}");
        assert!(debug.contains("audit"));
        assert!(debug.contains("first"));
        assert!(debug.contains("second"));
    }
}

#[cfg(feature = "query-builder")]
mod query_builder_smoke {
    use spatie_query_builder::{
        AllowedFilter, AllowedInclude, AllowedSort, Config, FilterOperator, QueryBuilderRequest,
    };

    #[test]
    fn request_parsing_reads_all_parameter_groups() {
        let config = Config::default();
        assert_eq!(config.delimiter, ",");
        assert!(config.filter_value_splitting_enabled);
        assert!(!config.disable_invalid_filter_query_exception);
        assert_eq!(config.parameters.filter.as_deref(), Some("filter"));

        let request = QueryBuilderRequest::from_query(
            "filter[name]=Alice&filter[active]=true&sort=-created_at,id&include=posts,comments&fields[users]=id,name&append=full_name",
        )
        .expect("valid query string");
        let filters = request.filters(&config);
        assert_eq!(filters.get("name").and_then(|value| value.as_str()), Some("Alice"));
        assert_eq!(filters.get("active").and_then(|value| value.as_bool()), Some(true));
        assert_eq!(request.sorts(&config), vec!["-created_at".to_owned(), "id".to_owned()]);
        assert_eq!(request.includes(&config), vec!["posts".to_owned(), "comments".to_owned()]);
        assert_eq!(request.appends(&config), vec!["full_name".to_owned()]);
        let fields = request.fields(&config);
        assert_eq!(
            fields.get("users"),
            Some(&vec!["id".to_owned(), "name".to_owned()])
        );

        assert!(QueryBuilderRequest::from_query("?filter[name]=Bob").is_ok());
        assert!(QueryBuilderRequest::from_query("filter[name=oops").is_err());
    }

    #[test]
    fn allowlists_and_reexport_identity() {
        let filter = AllowedFilter::<()>::exact("name").internal_name("users.name");
        let sort = AllowedSort::<()>::field("created_at")
            .descending()
            .internal_name("users.created_at");
        let include = AllowedInclude::<()>::callback("posts", |builder| Ok(builder));

        assert!(format!("{filter:?}").contains("users.name"));
        assert!(format!("{sort:?}").contains("users.created_at"));
        assert!(format!("{include:?}").contains("posts"));
        assert_eq!(FilterOperator::Equal, FilterOperator::Equal);
        assert_ne!(FilterOperator::Dynamic, FilterOperator::GreaterThan);

        crates_audit::query_builder_surface::builder_reexport_identity();
        assert!(crates_audit::query_builder_surface::provider_debug().contains("query-builder"));
        let _ = crates_audit::query_builder_surface::from_env_signature();
    }
}

#[cfg(feature = "cashier")]
mod cashier_smoke {
    use laravel_cashier::{
        CashierConfig, DEFAULT_API_BASE, STRIPE_VERSION, SubscriptionStatus, VERSION, format_english,
        format_locale,
    };

    #[test]
    fn config_paths_flags_and_redaction() {
        let mut config = CashierConfig::default();
        assert_eq!(config.currency, "usd");
        assert_eq!(config.currency_locale, "en");
        assert_eq!(config.webhook_tolerance, 300);
        assert_eq!(config.path, "stripe");
        assert!(config.registers_routes && config.registers_migrations);
        assert_eq!(config.webhook_path(), "/stripe/webhook");
        assert_eq!(config.payment_path("pi_123"), "/stripe/payment/pi_123");

        config.path = "/billing/".to_owned();
        assert_eq!(config.webhook_path(), "/billing/webhook");
        config.path = "stripe".to_owned();

        config.secret = Some("sk_test_should_be_redacted".to_owned());
        config.webhook_secret = Some("whsec_should_be_redacted".to_owned());
        let debug = format!("{config:?}");
        assert!(debug.contains("[redacted]"));
        assert!(!debug.contains("sk_test_should_be_redacted"));
        assert!(!debug.contains("whsec_should_be_redacted"));

        config.ignore_routes();
        config.ignore_migrations();
        config.keep_past_due_subscriptions_active();
        config.keep_incomplete_subscriptions_active();
        config.calculate_taxes();
        assert!(!config.registers_routes && !config.registers_migrations);
        assert!(!config.deactivate_past_due && !config.deactivate_incomplete);
        assert!(config.calculates_taxes);

        assert!(!config.sends_payment_notifications());
        config.payment_notification = Some("true".to_owned());
        assert!(config.sends_payment_notifications());
    }

    #[test]
    fn money_formatting_and_constants() {
        assert_eq!(format_english(1000, "usd"), "$10.00");
        assert_eq!(format_english(123_456_789, "usd"), "$1,234,567.89");
        assert_eq!(format_english(-550, "eur"), "-€5.50");
        assert_eq!(format_english(1000, "jpy"), "¥1,000");

        assert_eq!(format_locale(123_456, "usd", "en"), "$1,234.56");
        assert_eq!(format_locale(1000, "jpy", "en"), "¥1,000");
        assert_eq!(format_locale(123_456, "eur", "de"), "1.234,56\u{a0}€");
        assert_eq!(format_locale(123_456, "eur", "fr"), "1\u{202f}234,56\u{a0}€");

        assert_eq!(VERSION, "16.11.0");
        assert_eq!(STRIPE_VERSION, "2026-08-26.dahlia");
        assert_eq!(DEFAULT_API_BASE, "https://api.stripe.com");
        assert_eq!(SubscriptionStatus::ACTIVE, "active");
        assert_eq!(SubscriptionStatus::PAST_DUE, "past_due");

        crates_audit::cashier_surface::assert_subscription_model();
        let _ = crates_audit::cashier_surface::from_env_signature();
    }
}

#[cfg(feature = "sanctum")]
mod sanctum_smoke {
    use laravel_sanctum::{
        AccessToken, HasAbilities, PersonalAccessToken, Sanctum, SanctumConfig, SanctumServiceProvider,
        TransientToken,
    };

    #[test]
    fn config_and_token_abilities() {
        let config = SanctumConfig::default();
        assert_eq!(config.guard, vec!["web".to_owned()]);
        assert_eq!(config.prefix, "sanctum");
        assert!(config.routes);
        assert!(config.last_used_at);
        assert!(config.expiration.is_none());
        assert_eq!(config.token_prefix, "");

        assert_eq!(Sanctum::CURRENT_REQUEST_HOST, "__SANCTUM_CURRENT_REQUEST_HOST__");
        assert_eq!(Sanctum::current_request_host(), ",__SANCTUM_CURRENT_REQUEST_HOST__");

        let token = TransientToken;
        assert!(token.can("*"));
        assert!(token.can("anything"));
        assert!(!token.cant("anything"));

        let access = AccessToken::from(token);
        assert!(access.is_transient());
        assert!(access.personal().is_none());
        assert!(access.can("any-ability"));
        let clone = access.clone();
        assert!(clone.into_personal().is_none());

        let provider = SanctumServiceProvider::new()
            .stateful_api()
            .ignore_migrations()
            .get_access_token_from_request_using(|request| {
                request.header("x-audit-token").map(str::to_owned)
            })
            .authenticate_access_tokens_using(|_token, valid| valid);
        let _ = format!("{:?}", std::any::type_name_of_val(&provider));

        crates_audit::sanctum_surface::assert_token_model();
        fn assert_token_model<M: laravel::model::Model>() {}
        assert_token_model::<PersonalAccessToken>();
        let _ = crates_audit::sanctum_surface::from_env_signature();
    }
}

#[cfg(feature = "mcp")]
mod mcp_smoke {
    use laravel_mcp::schema::JsonSchema;
    use laravel_mcp::server::Server;
    use laravel_mcp::{
        ErrorCode, JsonRpcException, Mcp, McpConfig, McpServiceProvider, Request, UriTemplate,
    };

    #[derive(Debug, Clone, Copy, Default)]
    struct SmokeServer;

    impl Server for SmokeServer {
        fn name(&self) -> String {
            "Smoke Server".to_owned()
        }

        fn version(&self) -> String {
            "1.0.0".to_owned()
        }
    }

    #[test]
    fn config_registry_and_provider() {
        let config = McpConfig::default();
        assert!(config.allowed_origins.is_empty());
        assert_eq!(config.tool_search_max_tool_calls, 10);
        assert_eq!(config.tool_search_max_output_bytes, 65_536);
        assert!(config.clients.is_empty());

        let mut registry = Mcp::default();
        let web = registry.web("/mcp/{team}/audit", SmokeServer);
        assert_eq!(web.uri(), "/mcp/{team}/audit");
        assert_eq!(web.parameter_names(), vec!["team".to_owned()]);
        assert_eq!(web.server().name(), "Smoke Server");
        registry.local("audit", SmokeServer);
        assert_eq!(registry.get_local_server("audit").expect("local").version(), "1.0.0");
        assert!(registry.get_web_server("mcp/{team}/audit").is_some());
        assert_eq!(registry.servers().len(), 2);
        assert_eq!(registry.web_servers().count(), 1);
        assert!(format!("{registry:?}").contains("audit"));

        let provider = McpServiceProvider::new().routes(|mcp| {
            mcp.local("routed", SmokeServer);
        });
        assert!(provider.registry().get_local_server("routed").is_some());
        crates_audit::mcp_surface::assert_mcp_service_provider();
    }

    #[test]
    fn schema_request_and_uri_template() {
        let schema = JsonSchema;
        let object = schema.object([
            (
                "location".to_owned(),
                schema.string().description("The city.").required(),
            ),
            (
                "units".to_owned(),
                schema
                    .string()
                    .enum_values(["celsius", "fahrenheit"])
                    .default("celsius"),
            ),
        ]);
        let value = object.to_value();
        assert_eq!(value["required"].to_string(), r#"["location"]"#);
        assert_eq!(value["properties"]["units"]["default"], "celsius");

        let request = Request::default();
        assert!(request.missing("location"));
        assert!(!request.has("location"));
        assert_eq!(request.integer_or("count", 7), 7);
        assert_eq!(request.string("location"), None);

        let template = UriTemplate::new("file://users/{userId}/files/{fileId}");
        let variables = template
            .matches("file://users/7/files/report")
            .expect("valid uri")
            .expect("matches");
        assert_eq!(variables.get("userId").and_then(|v| v.as_str()), Some("7"));
        assert_eq!(variables.get("fileId").and_then(|v| v.as_str()), Some("report"));
        let fixed = UriTemplate::new("file://users/fixed/{fileId}");
        assert!(
            fixed
                .matches("file://users/other/report")
                .expect("valid uri")
                .is_none()
        );

        assert_eq!(ErrorCode::ParseError.value(), -32700);
        assert_eq!(ErrorCode::InvalidRequest.value(), -32600);
        assert_eq!(ErrorCode::InternalError.value(), -32603);
        let exception = JsonRpcException::new("bad request", ErrorCode::InvalidRequest.value(), None);
        assert_eq!(exception.to_string(), "bad request");
    }
}

#[cfg(feature = "combined-postgres")]
#[test]
fn combined_postgres_unifies_all_crates_on_laravel_rust_0_4_0() {
    let enabled = crates_audit::enabled_audit_crates();
    assert_eq!(enabled.len(), 10, "enabled crates: {enabled:?}");
    for expected in [
        "laravel-fortify 0.7.0",
        "laravel-passkey 0.5.0",
        "laravel-rust-fortify 0.4.0",
        "spatie-laravel-permission 0.1.7",
        "spatie-laravel-activitylog 0.2.6",
        "spatie-laravel-package-tools 0.1.10",
        "spatie-laravel-query-builder 0.1.3",
        "laravel-cashier 0.6.0",
        "laravel-sanctum 0.4.1",
        "laravel-mcp 0.5.0",
    ] {
        assert!(enabled.contains(&expected), "missing {expected}");
    }

    assert_eq!(crates_audit::baseline_surface::laravel_version(), "0.4.0");
    assert_eq!(crates_audit::baseline_surface::postgres_default_port(), 5432);

    // Every package's config section / model / provider surface must reference the same
    // `laravel-rust = "=0.4.0"` types as this test crate's direct dependency.
    let _ = crates_audit::fortify_surface::from_env_signature();
    let _ = crates_audit::passkey_surface::from_env_signature();
    let _ = crates_audit::rust_fortify_surface::totp_code_result().expect("valid base32");
    let _ = crates_audit::permission_surface::from_env_signature();
    let _migrations = crates_audit::activitylog_surface::migrations_type_identity();
    crates_audit::package_tools_surface::assert_package_service_provider();
    let _ = crates_audit::query_builder_surface::from_env_signature();
    crates_audit::query_builder_surface::builder_reexport_identity();
    let _ = crates_audit::cashier_surface::from_env_signature();
    let _ = crates_audit::sanctum_surface::from_env_signature();
    let _ = crates_audit::mcp_surface::from_env_signature();

    crates_audit::passkey_surface::assert_passkey_model();
    crates_audit::permission_surface::assert_role_model();
    crates_audit::activitylog_surface::assert_activity_model();
    crates_audit::cashier_surface::assert_subscription_model();
    crates_audit::sanctum_surface::assert_token_model();
    crates_audit::mcp_surface::assert_mcp_service_provider();
}
