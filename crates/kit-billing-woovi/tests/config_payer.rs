//! Configuration, payer normalization, and capability contract tests.
//!
//! RSA material is generated at runtime: no private key literal is ever
//! committed to the repository.

use std::sync::OnceLock;
use std::time::Duration;

use kit_billing_woovi::{
    DEFAULT_LIVE_API_BASE_URL, DEFAULT_PUBLIC_KEY_CACHE_TTL, DEFAULT_SANDBOX_API_BASE_URL,
    DEFAULT_TIMEOUT, WooviBillingProvider, WooviConfig, WooviCustomerInput,
    normalize_and_validate_phone, normalize_and_validate_tax_id,
};
use kit_core::billing::{
    BillingEnvironment, BillingError, BillingProvider, BillingProviderId, CountryCode,
    PayerMetadata, PaymentMethodKind, TaxIdPolicy,
};
use rand::SeedableRng;
use rand::rngs::ChaCha8Rng;
use rsa::PrivateKey;
use rsa::pkcs8::{EncodePublicKey, LineEnding};

const APP_ID: &str = "app_live_secret_123";

/// One runtime-generated 1024-bit RSA key pair, shared by every test in this binary.
fn public_key_pem() -> &'static str {
    static PEM: OnceLock<String> = OnceLock::new();
    PEM.get_or_init(|| {
        let mut rng = ChaCha8Rng::from_seed([9_u8; 32]);
        let private = PrivateKey::new(&mut rng, 1024).expect("1024-bit key");
        private
            .to_public_key()
            .to_public_key_pem(LineEnding::LF)
            .expect("public key pem")
    })
}

fn payer() -> PayerMetadata {
    PayerMetadata {
        email: "ada@example.test".to_owned(),
        name: Some("Ada Lovelace".to_owned()),
        tax_id: Some("123.456.789-09".to_owned()),
        tax_id_type: Some("br_cpf".to_owned()),
        phone: Some("+55 11 99999-0000".to_owned()),
        country: Some(CountryCode::BR),
        extra: std::collections::BTreeMap::new(),
    }
}

#[test]
fn config_defaults_follow_the_environment() {
    let sandbox = WooviConfig::new(APP_ID, BillingEnvironment::Sandbox);
    assert_eq!(sandbox.api_base_url, DEFAULT_SANDBOX_API_BASE_URL);
    assert_eq!(sandbox.api_base_url, "https://api.woovi-sandbox.com");
    assert_eq!(sandbox.timeout, DEFAULT_TIMEOUT);
    assert_eq!(sandbox.timeout, Duration::from_secs(30));
    assert_eq!(sandbox.public_key_cache_ttl, DEFAULT_PUBLIC_KEY_CACHE_TTL);
    assert_eq!(sandbox.public_key_cache_ttl, Duration::from_secs(3600));
    assert!(!sandbox.ensure_same_tax_id);
    assert!(sandbox.webhook_public_keys_pem.is_empty());
    assert_eq!(sandbox.webhook_hmac_secret, None);
    assert_eq!(sandbox.webhook_auth_header, None);
    sandbox.validate().expect("sandbox config is valid");

    let live = WooviConfig::new(APP_ID, BillingEnvironment::Live);
    assert_eq!(live.api_base_url, DEFAULT_LIVE_API_BASE_URL);
    assert_eq!(live.api_base_url, "https://api.woovi.com");
    live.validate().expect("live config is valid");

    // Builders are the only way to change a field, and every one returns Self.
    let custom = WooviConfig::new(APP_ID, BillingEnvironment::Sandbox)
        .app_id("app_other")
        .api_base_url("http://127.0.0.1:8080")
        .timeout(Duration::from_secs(5))
        .public_key_cache_ttl(Duration::from_secs(60))
        .ensure_same_tax_id(true)
        .environment(BillingEnvironment::Live);
    assert_eq!(custom.app_id, "app_other");
    assert_eq!(custom.api_base_url, "http://127.0.0.1:8080");
    assert_eq!(custom.timeout, Duration::from_secs(5));
    assert_eq!(custom.public_key_cache_ttl, Duration::from_secs(60));
    assert!(custom.ensure_same_tax_id);
    assert_eq!(custom.environment, BillingEnvironment::Live);
}

#[test]
fn config_debug_redacts_secrets_and_reports_public_key_count() {
    let config = WooviConfig::new(APP_ID, BillingEnvironment::Live)
        .webhook_public_keys_pem([public_key_pem().to_owned()])
        .webhook_hmac_secret("whsec_hmac_secret_value")
        .webhook_auth_header("origin_secret_value");
    let debug = format!("{config:?}");

    for secret in [
        APP_ID,
        "whsec_hmac_secret_value",
        "origin_secret_value",
        "BEGIN PUBLIC KEY",
    ] {
        assert!(!debug.contains(secret), "secret leaked for `{secret}`: {debug}");
    }
    assert!(debug.contains("app_id: \"[redacted]\""), "{debug}");
    assert!(
        debug.contains("webhook_hmac_secret: Some(\"[redacted]\")"),
        "{debug}"
    );
    assert!(
        debug.contains("webhook_auth_header: Some(\"[redacted]\")"),
        "{debug}"
    );
    assert!(debug.contains("webhook_public_keys_count: 1"), "{debug}");
    assert!(debug.contains("Live"), "{debug}");

    // Empty secrets stay visibly empty instead of pretending to be set.
    let debug = format!("{:?}", WooviConfig::new("", BillingEnvironment::Sandbox));
    assert!(debug.contains("app_id: \"\""), "{debug}");
    assert!(debug.contains("webhook_hmac_secret: None"), "{debug}");
    assert!(debug.contains("webhook_public_keys_count: 0"), "{debug}");
    assert!(!debug.contains("[redacted]"), "{debug}");
}

#[test]
fn provider_debug_redacts_app_id() {
    let config = WooviConfig::new(APP_ID, BillingEnvironment::Sandbox)
        .webhook_hmac_secret("whsec_hmac_secret_value")
        .webhook_auth_header("origin_secret_value");
    let provider = WooviBillingProvider::new(config).expect("provider");
    let debug = format!("{provider:?}");
    for secret in [APP_ID, "whsec_hmac_secret_value", "origin_secret_value"] {
        assert!(!debug.contains(secret), "secret leaked: {debug}");
    }
    assert!(debug.contains("[redacted]"), "{debug}");
    assert_eq!(provider.id(), BillingProviderId::Woovi);
    assert_eq!(provider.environment(), BillingEnvironment::Sandbox);
}

#[test]
fn config_validation_rejects_blank_app_id_invalid_headers_urls_zero_durations_and_bad_pem() {
    let blank = WooviConfig::new("   ", BillingEnvironment::Sandbox);
    assert!(matches!(
        blank.validate(),
        Err(BillingError::InvalidRequest(message)) if message.contains("app_id")
    ));

    // A newline would smuggle a second header: rejected as an invalid value.
    let newline = WooviConfig::new("app_id\nx-injected: 1", BillingEnvironment::Sandbox);
    assert!(matches!(
        newline.validate(),
        Err(BillingError::InvalidRequest(message)) if message.contains("header value")
    ));

    let bad_auth_header = WooviConfig::new(APP_ID, BillingEnvironment::Sandbox)
        .webhook_auth_header("origin\r\nx-injected: 1");
    assert!(matches!(
        bad_auth_header.validate(),
        Err(BillingError::InvalidRequest(message)) if message.contains("webhook_auth_header")
    ));

    // An empty auth header means "not configured" rather than invalid.
    WooviConfig::new(APP_ID, BillingEnvironment::Sandbox)
        .webhook_auth_header("   ")
        .validate()
        .expect("blank auth header is treated as absent");

    for bad_url in [
        "not a url",
        "ftp://api.woovi.test",
        "https://",
        "/api/v1",
        "mailto:billing@example.test",
    ] {
        let config = WooviConfig::new(APP_ID, BillingEnvironment::Sandbox).api_base_url(bad_url);
        assert!(
            matches!(config.validate(), Err(BillingError::InvalidRequest(_))),
            "`{bad_url}` must be rejected"
        );
    }

    assert!(matches!(
        WooviConfig::new(APP_ID, BillingEnvironment::Sandbox)
            .timeout(Duration::ZERO)
            .validate(),
        Err(BillingError::InvalidRequest(message)) if message.contains("timeout")
    ));
    assert!(matches!(
        WooviConfig::new(APP_ID, BillingEnvironment::Sandbox)
            .public_key_cache_ttl(Duration::ZERO)
            .validate(),
        Err(BillingError::InvalidRequest(message)) if message.contains("public_key_cache_ttl")
    ));

    for bad_pem in [
        "not a pem".to_owned(),
        "-----BEGIN PUBLIC KEY-----\nZm9v\n-----END PUBLIC KEY-----".to_owned(),
    ] {
        let config =
            WooviConfig::new(APP_ID, BillingEnvironment::Sandbox).webhook_public_keys_pem([bad_pem]);
        assert!(
            matches!(config.validate(), Err(BillingError::InvalidRequest(message)) if message.contains("webhook_public_keys_pem")),
            "unparseable PEM must be rejected"
        );
    }

    // The runtime-generated key is accepted.
    WooviConfig::new(APP_ID, BillingEnvironment::Sandbox)
        .webhook_public_keys_pem([public_key_pem().to_owned()])
        .validate()
        .expect("valid PEM");
}

#[test]
fn tax_id_normalization_accepts_cpf_and_cnpj_and_errors_never_echo_the_value() {
    assert_eq!(
        normalize_and_validate_tax_id("123.456.789-09").expect("cpf"),
        "12345678909"
    );
    assert_eq!(
        normalize_and_validate_tax_id(" 12.345.678/0001-95 ").expect("cnpj"),
        "12345678000195"
    );
    // Sandbox synthetic identifiers must work: check digits are not verified.
    assert_eq!(
        normalize_and_validate_tax_id("000.000.000-00").expect("sandbox cpf"),
        "00000000000"
    );
    assert_eq!(
        normalize_and_validate_tax_id("00000000000000").expect("sandbox cnpj"),
        "00000000000000"
    );

    for invalid in ["", "   ", "123.456.789", "1234567890", "123456789012", "abcdefghijk", "1234567890a"] {
        let error = normalize_and_validate_tax_id(invalid).expect_err("invalid tax id");
        let message = error.to_string();
        assert!(
            !message.contains("1234567890"),
            "PII leaked in `{message}`"
        );
        assert!(
            matches!(error, BillingError::InvalidRequest(_)),
            "unexpected error kind"
        );
    }
}

#[test]
fn phone_normalization_handles_br_and_international_numbers_without_echoing_pii() {
    // 10- and 11-digit Brazilian numbers get the `55` country code.
    assert_eq!(
        normalize_and_validate_phone("+55 11 99999-0000").expect("mobile"),
        "5511999990000"
    );
    assert_eq!(
        normalize_and_validate_phone("(11) 99999-0000").expect("national mobile"),
        "5511999990000"
    );
    assert_eq!(
        normalize_and_validate_phone("(11) 3333-4444").expect("landline"),
        "551133334444"
    );
    assert_eq!(
        normalize_and_validate_phone("+551133334444").expect("landline with country code"),
        "551133334444"
    );
    // Already international numbers with 12+ digits are passed through untouched.
    // An 11-digit number is ambiguous (US `1xxx` vs BR DDD+9 digits), and the
    // documented rule treats 10-11 digits as Brazilian, so it gets `55`.
    assert_eq!(
        normalize_and_validate_phone("+1 415 555 0100").expect("11-digit number"),
        "5514155550100"
    );
    assert_eq!(
        normalize_and_validate_phone("+1 415 555 0100 1").expect("us number"),
        "141555501001"
    );
    assert_eq!(
        normalize_and_validate_phone("0044 20 7946 0958").expect("uk number"),
        "00442079460958"
    );

    for invalid in ["", "123456789", "1234567890123456", "not-a-phone-999", "+", "12345 67890 x"] {
        let error = normalize_and_validate_phone(invalid).expect_err("invalid phone");
        let message = error.to_string();
        assert!(
            !message.contains("notaphone999"),
            "PII leaked in `{message}`"
        );
        assert!(
            !message.contains("123456789"),
            "PII leaked in `{message}`"
        );
        assert!(matches!(error, BillingError::InvalidRequest(_)));
    }
}

#[test]
fn payer_metadata_maps_to_customer_input_and_debug_redacts_pii() {
    let customer = WooviCustomerInput::from_payer_metadata(&payer(), false).expect("customer");
    assert_eq!(customer.name, "Ada Lovelace");
    assert_eq!(customer.tax_id.as_deref(), Some("12345678909"));
    assert_eq!(customer.email.as_deref(), Some("ada@example.test"));
    assert_eq!(customer.phone.as_deref(), Some("5511999990000"));
    assert_eq!(customer.correlation_id, None);

    let json = serde_json::to_value(&customer).expect("customer json");
    assert_eq!(json["name"], "Ada Lovelace");
    assert_eq!(json["taxID"], "12345678909");
    assert_eq!(json["phone"], "5511999990000");
    assert!(json.get("correlationID").is_none(), "{json}");

    let debug = format!("{customer:?}");
    for pii in [
        "Ada Lovelace",
        "12345678909",
        "ada@example.test",
        "5511999990000",
    ] {
        assert!(!debug.contains(pii), "PII leaked: {debug}");
    }
    assert!(debug.contains("name: \"[redacted]\""), "{debug}");
    assert!(debug.contains("tax_id: Some(\"[redacted]\")"), "{debug}");
    assert!(debug.contains("correlation_id: None"), "{debug}");

    // Only `name` plus one contact identifier is enough for Woovi.
    let mut minimal = payer();
    minimal.tax_id = None;
    minimal.phone = None;
    minimal.tax_id_type = None;
    let customer = WooviCustomerInput::from_payer_metadata(&minimal, false).expect("email only");
    assert_eq!(customer.email.as_deref(), Some("ada@example.test"));
    assert_eq!(customer.tax_id, None);

    // `require_tax_id` turns a missing CPF/CNPJ into a hard error.
    let error = WooviCustomerInput::from_payer_metadata(&minimal, true).expect_err("tax id needed");
    assert!(matches!(error, BillingError::InvalidRequest(message) if message.contains("tax_id")));

    // A missing name, or no contact identifier at all, is rejected.
    let mut nameless = payer();
    nameless.name = Some("   ".to_owned());
    let error = WooviCustomerInput::from_payer_metadata(&nameless, false).expect_err("no name");
    assert!(matches!(error, BillingError::InvalidRequest(message) if message.contains("name")));

    let mut unreachable = payer();
    unreachable.name = Some("Ada Lovelace".to_owned());
    unreachable.tax_id = None;
    unreachable.email = String::new();
    unreachable.phone = None;
    let error =
        WooviCustomerInput::from_payer_metadata(&unreachable, false).expect_err("no contact");
    assert!(matches!(error, BillingError::InvalidRequest(message) if message.contains("at least one")));

    // Invalid payer values are rejected without echoing them.
    let mut bad_tax_id = payer();
    bad_tax_id.tax_id = Some("999.999.999".to_owned());
    let error = WooviCustomerInput::from_payer_metadata(&bad_tax_id, false).expect_err("bad cpf");
    assert!(!error.to_string().contains("999999999"), "{error}");

    let mut bad_phone = payer();
    bad_phone.phone = Some("call-me-maybe".to_owned());
    let error = WooviCustomerInput::from_payer_metadata(&bad_phone, false).expect_err("bad phone");
    assert!(!error.to_string().contains("callmemaybe"), "{error}");

    // The default redaction contract also holds for the empty struct.
    let debug = format!("{:?}", WooviCustomerInput::default());
    assert!(debug.contains("name: \"\""), "{debug}");
    assert!(!debug.contains("[redacted]"), "{debug}");
}

#[test]
fn capabilities_and_pix_automatico_tax_id_override() {
    let optional = WooviBillingProvider::new(WooviConfig::new(APP_ID, BillingEnvironment::Live))
        .expect("provider");
    let capabilities = optional.capabilities();
    assert!(capabilities.one_time_checkout);
    assert!(capabilities.hosted_checkout);
    assert!(capabilities.embedded_or_qr_checkout);
    assert!(!capabilities.recurring_card);
    assert!(capabilities.pix_one_time);
    assert!(capabilities.pix_automatico);
    assert!(capabilities.pix_manual_rebilling);
    assert!(!capabilities.free_trials);
    assert!(!capabilities.coupons);
    assert!(!capabilities.seat_quantity_pricing);
    assert!(!capabilities.metered_usage_billing);
    assert!(!capabilities.prepaid_credits);
    assert!(!capabilities.customer_portal);
    assert!(capabilities.partial_refunds);
    assert!(capabilities.refunds_subscription_charges);
    assert!(!capabilities.cancel_at_period_end);
    assert!(!capabilities.mid_cycle_plan_change);
    assert!(!capabilities.is_merchant_of_record);
    assert_eq!(capabilities.pix_tax_id_policy, TaxIdPolicy::Optional);
    assert!(!capabilities.webhook_has_timestamp);

    // Pix Automático always needs a CPF/CNPJ: the method override is stricter.
    let pix_automatico = optional.capabilities_for_method(PaymentMethodKind::PixAutomatico);
    assert_eq!(pix_automatico.pix_tax_id_policy, TaxIdPolicy::Required);
    assert!(pix_automatico.pix_automatico);
    assert_eq!(
        optional
            .capabilities_for_method(PaymentMethodKind::PixManual)
            .pix_tax_id_policy,
        TaxIdPolicy::Optional
    );
    assert_eq!(
        optional
            .capabilities_for_method(PaymentMethodKind::Card)
            .pix_tax_id_policy,
        TaxIdPolicy::Optional
    );

    // `ensure_same_tax_id` makes the CPF/CNPJ mandatory on every charge.
    let required = WooviBillingProvider::new(
        WooviConfig::new(APP_ID, BillingEnvironment::Live).ensure_same_tax_id(true),
    )
    .expect("provider");
    assert_eq!(
        required.capabilities().pix_tax_id_policy,
        TaxIdPolicy::Required
    );

    // Serde shape stays camelCase for the TypeScript-exported contract.
    let value = serde_json::to_value(capabilities).expect("capabilities json");
    assert_eq!(value["pixTaxIdPolicy"], "optional");
    assert_eq!(value["pixAutomatico"], true);
    assert_eq!(value["webhookHasTimestamp"], false);
}
