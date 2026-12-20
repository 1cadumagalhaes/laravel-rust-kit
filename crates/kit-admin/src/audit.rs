//! Append-only audit storage and secret redaction.
//!
//! [`PostgresAuditHook`] persists every dispatched
//! [`AuditEvent`](kit_core::extensions::AuditEvent) into `kit_audit_events`
//! after [`redact_audit_metadata`] replaces anything that looks like a secret.
//! The table rejects `UPDATE`, `DELETE`, and `TRUNCATE` at the database level,
//! so an audit trail can only grow.
//!
//! Hosts that must commit a domain mutation and its audit row atomically use
//! [`insert_audit_event_tx`] inside their own transaction and
//! [`dispatch_secondary_hooks`] afterwards, so a failing *secondary* sink can
//! never leave a committed mutation unaudited.

use async_trait::async_trait;
use kit_core::extensions::{AuditError, AuditEvent, AuditHook, AuditRegistry};
use kit_core::i18n::IsoDateTime;
use kit_core::tenancy::{AccountId, UserId};
use laravel::db;
use serde_json::{Map, Value};

use crate::error::AdminError;

/// Maximum nesting depth preserved by [`redact_audit_metadata`].
pub const MAX_REDACTION_DEPTH: usize = 16;

/// Placeholder written in place of a secret value.
pub const REDACTED: &str = "[redacted]";

/// Placeholder written in place of a container beyond [`MAX_REDACTION_DEPTH`].
pub const TRUNCATED: &str = "[truncated]";

/// Placeholder written in place of a PEM block.
pub const REDACTED_PEM: &str = "[redacted-pem]";

/// Normalized key fragments that mark a value as a secret.
pub const SECRET_MARKERS: [&str; 33] = [
    "password",
    "passwd",
    "secret",
    "token",
    "apikey",
    "privatekey",
    "accesskey",
    "clientsecret",
    "authorization",
    "cookie",
    "credential",
    "recoverycode",
    "totp",
    "passphrase",
    "signature",
    "webhooksecret",
    "hashkey",
    "piikey",
    "ssn",
    "taxid",
    "cpf",
    "cnpj",
    "creditcard",
    "cardnumber",
    "sessionid",
    "jwt",
    "bearer",
    "otp",
    "signingkey",
    "encryptionkey",
    "dsn",
    "connectionstring",
    "pixkey",
];

/// Additional card verification markers kept separate for readability.
const SECRET_MARKERS_EXTRA: [&str; 2] = ["cvv", "cvc"];

/// Recursively replace secret-looking values with `"[redacted]"`.
///
/// Object keys are lowercased and stripped of every non ASCII-alphanumeric
/// character before matching, so `clientSecret`, `client_secret`, and
/// `Client-Secret` all normalize to `clientsecret`. A key is a secret when the
/// normalized form equals or contains one of [`SECRET_MARKERS`].
///
/// Every remaining string value also passes through
/// [`scrub_secret_string`], so a `Bearer` token, a database URI with
/// credentials, or a PEM block embedded in an innocuous field never reaches
/// the audit table. Containers nested deeper than [`MAX_REDACTION_DEPTH`] are
/// replaced with `"[truncated]"`. Arrays keep their order and length.
#[must_use]
pub fn redact_audit_metadata(value: &Value) -> Value {
    redact_value(value, 0)
}

fn redact_value(value: &Value, depth: usize) -> Value {
    match value {
        Value::Object(map) => {
            if depth >= MAX_REDACTION_DEPTH {
                return Value::String(TRUNCATED.to_owned());
            }
            let mut redacted = Map::with_capacity(map.len());
            for (key, nested) in map {
                if is_secret_key(key) {
                    redacted.insert(key.clone(), Value::String(REDACTED.to_owned()));
                } else {
                    redacted.insert(key.clone(), redact_value(nested, depth + 1));
                }
            }
            Value::Object(redacted)
        }
        Value::Array(items) => {
            if depth >= MAX_REDACTION_DEPTH {
                return Value::String(TRUNCATED.to_owned());
            }
            Value::Array(
                items
                    .iter()
                    .map(|item| redact_value(item, depth + 1))
                    .collect(),
            )
        }
        Value::String(text) => Value::String(scrub_secret_string(text)),
        other => other.clone(),
    }
}

/// Remove secrets embedded inside an otherwise harmless string value.
///
/// Scrubs `Bearer <token>` (case-insensitive), URI userinfo credentials
/// (`postgres://user:pass@host/db` becomes `postgres://[redacted]@host/db` for
/// `postgres`, `postgresql`, `redis`, `mysql`, `amqp`, `http`, `https`, and any
/// other scheme), and `-----BEGIN ...` PEM blocks (`[redacted-pem]`).
#[must_use]
pub fn scrub_secret_string(input: &str) -> String {
    let without_pem = scrub_pem_blocks(input);
    let without_credentials = scrub_uri_credentials(&without_pem);
    scrub_bearer_tokens(&without_credentials)
}

fn scrub_pem_blocks(input: &str) -> String {
    const BEGIN: &str = "-----BEGIN";
    const END: &str = "-----END";
    const DASHES: &str = "-----";

    let mut out = String::with_capacity(input.len());
    let mut cursor = 0;
    while let Some(offset) = input[cursor..].find(BEGIN) {
        let start = cursor + offset;
        out.push_str(&input[cursor..start]);
        out.push_str(REDACTED_PEM);
        cursor = match input[start..].find(END) {
            Some(end_offset) => {
                let after_end = start + end_offset;
                // Skip the `-----END` token itself, then consume the dashes that
                // close the block, so no fragment of the label survives.
                let search_from = (after_end + END.len()).min(input.len());
                input[search_from..]
                    .find(DASHES)
                    .map_or(input.len(), |index| search_from + index + DASHES.len())
            }
            None => input.len(),
        };
    }
    out.push_str(&input[cursor..]);
    out
}

fn scrub_uri_credentials(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0;
    while let Some(offset) = input[cursor..].find("://") {
        let scheme_end = cursor + offset;
        let authority_start = scheme_end + "://".len();
        out.push_str(&input[cursor..authority_start]);
        let authority_len = input[authority_start..]
            .find(|character: char| {
                matches!(character, '/' | '?' | '#' | '"' | '\'')
                    || character.is_whitespace()
            })
            .unwrap_or(input.len() - authority_start);
        let authority = &input[authority_start..authority_start + authority_len];
        // Only a `user:password@` userinfo section is a credential; a bare
        // `user@host` or an `@` in the path stays untouched.
        match authority.rfind('@') {
            Some(index) if authority[..index].contains(':') => {
                out.push_str(REDACTED);
                out.push('@');
                cursor = authority_start + index + 1;
            }
            _ => cursor = authority_start,
        }
    }
    out.push_str(&input[cursor..]);
    out
}

fn scrub_bearer_tokens(input: &str) -> String {
    // `to_ascii_lowercase` keeps byte offsets aligned with `input`.
    let lowered = input.to_ascii_lowercase();
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0;
    while let Some(offset) = lowered[cursor..].find("bearer") {
        let start = cursor + offset;
        let keyword_end = start + "bearer".len();
        let boundary_before = input[..start]
            .chars()
            .next_back()
            .is_none_or(|character| !character.is_ascii_alphanumeric());
        let rest = &input[keyword_end..];
        let whitespace = rest.len() - rest.trim_start().len();
        if !boundary_before || whitespace == 0 {
            out.push_str(&input[cursor..keyword_end]);
            cursor = keyword_end;
            continue;
        }
        let token_start = keyword_end + whitespace;
        let token_len = input[token_start..]
            .find(char::is_whitespace)
            .unwrap_or(input.len() - token_start);
        out.push_str(&input[cursor..keyword_end]);
        out.push_str(&rest[..whitespace]);
        if token_len == 0 {
            cursor = token_start;
            continue;
        }
        out.push_str(REDACTED);
        cursor = token_start + token_len;
    }
    out.push_str(&input[cursor..]);
    out
}

/// Whether `key` normalizes to a secret marker.
#[must_use]
pub fn is_secret_key(key: &str) -> bool {
    let normalized = normalize_key(key);
    if normalized.is_empty() {
        return false;
    }
    SECRET_MARKERS
        .iter()
        .chain(SECRET_MARKERS_EXTRA.iter())
        .any(|marker| normalized.contains(marker))
}

fn normalize_key(key: &str) -> String {
    key.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|character| character.to_ascii_lowercase())
        .collect()
}

/// Records audit events into `kit_audit_events`.
#[derive(Debug, Clone, Copy, Default)]
pub struct PostgresAuditHook;

impl PostgresAuditHook {
    /// Create the hook.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// The hook name used in diagnostics and error messages.
    pub const NAME: &'static str = "kit-admin-postgres";
}

#[async_trait]
impl AuditHook for PostgresAuditHook {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    async fn record(&self, event: &AuditEvent) -> Result<(), AuditError> {
        let written = insert_audit_event(event)
            .await
            .map_err(|error| AuditError::HookFailed {
                hook: Self::NAME.to_owned(),
                message: error.to_string(),
            })?;
        if written == 0 {
            tracing::warn!(
                event_id = %event.id,
                action = %event.action,
                "audit event was not persisted because its id already exists"
            );
        }
        Ok(())
    }
}

/// Insert `event` on `$source` (the default connection or a transaction) and
/// return the number of rows written (`0` when the id already existed).
macro_rules! insert_audit_event_query {
    ($source:expr, $event:expr) => {{
        let event = $event;
        let id = event.id;
        let account_id = event.account_id.map(|account| account.as_uuid());
        let actor_id = event.actor_id.map(|actor| actor.as_uuid());
        let action = event.action.clone();
        let target_type = event.target_type.clone();
        let target_id = event.target_id.clone();
        let metadata = redact_audit_metadata(&event.metadata);
        let occurred_at = event.occurred_at.as_timestamp();

        db::query!(
            $source,
            "INSERT INTO kit_audit_events (
                id, account_id, actor_id, action, target_type, target_id, metadata, occurred_at
            )
            VALUES (
                {id}, {account_id}, {actor_id}, {action}, {target_type}, {target_id}, {metadata},
                {occurred_at}
            )
            ON CONFLICT (id) DO NOTHING"
        )
        .update()
        .await
    }};
}

/// Insert `event` on the default connection.
async fn insert_audit_event(event: &AuditEvent) -> laravel::Result<u64> {
    let connection = db::default_connection()?;
    insert_audit_event_query!(connection, event)
}

/// Insert `event` inside the caller's transaction.
///
/// The metadata is redacted exactly as [`PostgresAuditHook`] does, so the row
/// this writes is byte-identical to the one the hook would write. Using the
/// caller's transaction is what makes `mutation + audit row` all-or-nothing:
/// a failed audit insert rolls the mutation back.
///
/// # Errors
///
/// Returns [`AdminError::Audit`] when the insert fails.
pub async fn insert_audit_event_tx(
    tx: &mut db::Transaction<'_>,
    event: &AuditEvent,
) -> Result<(), AdminError> {
    let written = insert_audit_event_query!(tx, event)
        .map_err(|error| AdminError::Audit(error.to_string()))?;

    if written == 0 {
        tracing::warn!(
            event_id = %event.id,
            action = %event.action,
            "audit event was not persisted because its id already exists"
        );
    }
    Ok(())
}

/// Dispatch `event` to the registered hooks that are not the PostgreSQL sink.
///
/// Call this **after** the transaction that wrote the mutation and its
/// `kit_audit_events` row has committed: a secondary sink (a log shipper, a
/// SIEM forwarder) that fails must not roll back - or report failure for - an
/// already-committed, already-audited mutation. Failures are logged.
pub async fn dispatch_secondary_hooks(registry: Option<&AuditRegistry>, event: &AuditEvent) {
    let Some(registry) = registry else {
        return;
    };
    for hook in registry.hooks() {
        if hook.name() == PostgresAuditHook::NAME {
            continue;
        }
        if let Err(error) = hook.record(event).await {
            tracing::warn!(
                hook = hook.name(),
                event_id = %event.id,
                action = %event.action,
                %error,
                "secondary audit hook failed after the audit row was committed"
            );
        }
    }
}

/// Build a redacted admin audit event without dispatching it.
///
/// [`insert_audit_event_tx`] and [`dispatch_secondary_hooks`] take the result,
/// so a host can persist the event inside its own transaction and fan it out
/// afterwards.
#[must_use]
#[allow(
    clippy::needless_pass_by_value,
    reason = "callers build the metadata inline with `json!`; taking a reference would force a temporary binding at every call site"
)]
pub fn admin_audit_event(
    actor_id: UserId,
    account_id: Option<AccountId>,
    action: &str,
    target_type: &str,
    target_id: Option<&str>,
    metadata: Value,
) -> AuditEvent {
    let mut event = AuditEvent::new(action, redact_audit_metadata(&metadata));
    event.actor_id = Some(actor_id);
    event.account_id = account_id;
    event.target_type = Some(target_type.to_owned());
    event.target_id = target_id.map(ToOwned::to_owned);
    event
}

/// Build and dispatch an admin audit event.
///
/// When `registry` is bound the event goes through every registered hook.
/// Without a registry the event is written directly through
/// [`PostgresAuditHook`], so an admin mutation is never silently unaudited.
///
/// # Errors
///
/// Returns [`AdminError::Audit`] when the sink cannot record the event.
pub async fn emit_admin_audit(
    registry: Option<&AuditRegistry>,
    actor_id: UserId,
    account_id: Option<AccountId>,
    action: &str,
    target_type: &str,
    target_id: Option<&str>,
    metadata: Value,
) -> Result<(), AdminError> {
    let event = admin_audit_event(
        actor_id,
        account_id,
        action,
        target_type,
        target_id,
        metadata,
    );

    match registry {
        Some(registry) => registry
            .dispatch(&event)
            .await
            .map_err(|error| AdminError::Audit(error.to_string())),
        None => PostgresAuditHook::new()
            .record(&event)
            .await
            .map_err(|error| AdminError::Audit(error.to_string())),
    }
}

/// The audit timestamp of a freshly built event.
#[must_use]
pub fn now_iso() -> IsoDateTime {
    IsoDateTime::now()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn redacts_nested_secret_keys_and_preserves_safe_fields() {
        let input = json!({
            "flag_key": "checkout.v2",
            "user_id": "0190f3f1-0000-7000-8000-000000000001",
            "status": "updated",
            "password": "hunter2",
            "api_key": "key-123",
            "apiKey": "key-456",
            "clientSecret": "shh",
            "webhook_secret": "whsec",
            "tax_id": "12345678900",
            "authorization": "Bearer abc",
            "nested": {
                "token": "t",
                "keep": 1,
                "deeper": [{"passphrase": "p"}, {"ok": true}]
            }
        });

        let redacted = redact_audit_metadata(&input);

        assert_eq!(redacted["flag_key"], json!("checkout.v2"));
        assert_eq!(
            redacted["user_id"],
            json!("0190f3f1-0000-7000-8000-000000000001")
        );
        assert_eq!(redacted["status"], json!("updated"));
        assert_eq!(redacted["password"], json!(REDACTED));
        assert_eq!(redacted["api_key"], json!(REDACTED));
        assert_eq!(redacted["apiKey"], json!(REDACTED));
        assert_eq!(redacted["clientSecret"], json!(REDACTED));
        assert_eq!(redacted["webhook_secret"], json!(REDACTED));
        assert_eq!(redacted["tax_id"], json!(REDACTED));
        assert_eq!(redacted["authorization"], json!(REDACTED));
        assert_eq!(redacted["nested"]["token"], json!(REDACTED));
        assert_eq!(redacted["nested"]["keep"], json!(1));
        assert_eq!(redacted["nested"]["deeper"][0]["passphrase"], json!(REDACTED));
        assert_eq!(redacted["nested"]["deeper"][1]["ok"], json!(true));
    }

    #[test]
    fn redacts_every_declared_marker_and_their_case_variants() {
        for marker in SECRET_MARKERS {
            let key = marker.to_uppercase();
            assert!(is_secret_key(&key), "{key}");
            let value = redact_audit_metadata(&json!({ key.clone(): "x" }));
            assert_eq!(value[key], json!(REDACTED));
        }
        for marker in SECRET_MARKERS_EXTRA {
            assert!(is_secret_key(marker));
        }
        assert!(is_secret_key("client_secret"));
        assert!(is_secret_key("X-Api-Key"));
        assert!(!is_secret_key("flag_key"));
        assert!(!is_secret_key("user_id"));
    }

    #[test]
    fn truncates_values_beyond_the_depth_limit() {
        let mut value = json!("leaf");
        for _ in 0..(MAX_REDACTION_DEPTH + 4) {
            value = json!({ "nested": value });
        }
        let redacted = redact_audit_metadata(&value);
        let serialized = serde_json::to_string(&redacted).expect("serialize");
        assert!(serialized.contains(TRUNCATED), "{serialized}");
    }

    #[test]
    fn scrubs_embedded_bearer_tokens_uri_credentials_and_pem_blocks() {
        assert_eq!(
            scrub_secret_string("Authorization: Bearer abc.def-123 ok"),
            format!("Authorization: Bearer {REDACTED} ok")
        );
        assert_eq!(
            scrub_secret_string("token bEaReR xyz"),
            format!("token bEaReR {REDACTED}")
        );
        assert_eq!(
            scrub_secret_string("connect postgres://app:hunter2@db.local:5432/app now"),
            format!("connect postgres://{REDACTED}@db.local:5432/app now")
        );
        for scheme in ["postgresql", "redis", "mysql", "amqp", "http", "https"] {
            let input = format!("{scheme}://user:pass@host/db");
            assert_eq!(
                scrub_secret_string(&input),
                format!("{scheme}://{REDACTED}@host/db")
            );
        }
        assert_eq!(
            scrub_secret_string("-----BEGIN RSA PRIVATE KEY-----\nMIIE\n-----END RSA PRIVATE KEY-----"),
            REDACTED_PEM
        );
        assert_eq!(
            scrub_secret_string("before -----BEGIN CERT-----x-----END CERT----- after"),
            format!("before {REDACTED_PEM} after")
        );
    }

    #[test]
    fn keeps_harmless_strings_and_bare_userinfo_untouched() {
        for input in [
            "flag.checkout.v2",
            "updated",
            "https://example.test/admin/users",
            "ssh://git@example.test/repo",
            "no url here",
        ] {
            assert_eq!(scrub_secret_string(input), input);
        }
    }

    #[test]
    fn scrubs_secrets_nested_in_metadata_strings() {
        let redacted = redact_audit_metadata(&json!({
            "note": "retry with postgres://app:pw@db/app and Bearer tok123",
            "list": ["Bearer abc", "plain"],
        }));
        assert_eq!(
            redacted["note"],
            json!(format!(
                "retry with postgres://{REDACTED}@db/app and Bearer {REDACTED}"
            ))
        );
        assert_eq!(
            redacted["list"],
            json!([format!("Bearer {REDACTED}"), "plain"])
        );
    }

    #[test]
    fn the_hook_name_is_stable() {
        assert_eq!(PostgresAuditHook::new().name(), "kit-admin-postgres");
        assert_eq!(PostgresAuditHook::NAME, "kit-admin-postgres");
    }
}
