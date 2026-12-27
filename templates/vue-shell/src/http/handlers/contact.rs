//! Public contact form handlers (`GET /contact`, `POST /contact`).
//!
//! Submissions are rate-limited per salted SHA-256 IP hash, protected by a
//! silent honeypot field (`website`), strictly validated, and persisted to
//! `contact_submissions` without a `RETURNING` clause so the RLS `SELECT`
//! policy is never triggered by an unscoped `app_user`.

use std::collections::BTreeMap;

use kit_core::{ActorContext, FlashLevel, FlashMessageDto, compute_payload_sha256};
use laravel::http::{IntoResponse, Json, Redirect, Request, Response, StatusCode};
use laravel::inertia::{self, ValidationErrors};
use laravel::rate_limit::{self, Limit};
use serde::Serialize;
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::config::kit;

/// Maximum contact submissions allowed per client IP hash per minute.
pub const RATE_LIMIT_PER_MINUTE: u32 = 5;

/// Silent anti-spam honeypot field name.
pub const HONEYPOT_FIELD: &str = "website";

/// Validation limits mirrored by `contact_submissions` CHECK constraints.
pub const NAME_MIN_LEN: usize = 2;
pub const NAME_MAX_LEN: usize = 120;
pub const EMAIL_MIN_LEN: usize = 3;
pub const EMAIL_MAX_LEN: usize = 254;
pub const SUBJECT_MIN_LEN: usize = 3;
pub const SUBJECT_MAX_LEN: usize = 160;
pub const MESSAGE_MIN_LEN: usize = 10;
pub const MESSAGE_MAX_LEN: usize = 5000;

const DEFAULT_IP_HASH_SALT: &str = "contact-ip-v1";
const DEFAULT_CONTACT_EMAIL: &str = "privacy@example.com";
const CONTACT_ROUTE: &str = "/contact";

/// Raw contact submission fields extracted from the request body.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContactInput {
    pub name: String,
    pub email: String,
    pub subject: String,
    pub message: String,
    pub website: String,
}

/// Sanitized, validated contact submission ready for storage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedContact {
    pub name: String,
    pub email: String,
    pub subject: String,
    pub message: String,
}

/// Client-side form length limits shared on `Public/Contact`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContactLimitsDto {
    pub name_max: usize,
    pub email_max: usize,
    pub subject_max: usize,
    pub message_min: usize,
    pub message_max: usize,
}

/// Inertia props for `Public/Contact`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContactPageProps {
    pub app_name: String,
    pub contact_email: String,
    pub support_notice: String,
    pub honeypot_field: String,
    pub limits: ContactLimitsDto,
}

/// Renders the `Public/Contact` Inertia page.
///
/// # Errors
///
/// Returns a Laravel error only if response serialization fails.
pub async fn show(request: Request) -> laravel::Result<Response> {
    let pt_br = is_pt_br(&resolve_locale(&request));
    let app_name = resolve_app_name();
    let contact_email = resolve_contact_email();

    let support_notice = if pt_br {
        format!(
            "Envie sua dúvida ou solicitação para a equipe do {}. Respondemos assim que possível.",
            app_name
        )
    } else {
        format!(
            "Send your question or request to the {} team. We respond as soon as possible.",
            app_name
        )
    };

    let props = ContactPageProps {
        app_name,
        contact_email,
        support_notice,
        honeypot_field: HONEYPOT_FIELD.to_owned(),
        limits: ContactLimitsDto {
            name_max: NAME_MAX_LEN,
            email_max: EMAIL_MAX_LEN,
            subject_max: SUBJECT_MAX_LEN,
            message_min: MESSAGE_MIN_LEN,
            message_max: MESSAGE_MAX_LEN,
        },
    };

    Ok(inertia::render("Public/Contact", props).into_response())
}

/// Validates and stores a public contact submission.
///
/// # Errors
///
/// Returns a Laravel error only if response serialization fails.
pub async fn submit(request: Request) -> laravel::Result<Response> {
    let pt_br = is_pt_br(&resolve_locale(&request));
    let pure_json = wants_pure_json(&request);

    let body = match request.parse::<Map<String, Value>>() {
        Ok(map) => map,
        Err(_) => {
            let message = if pt_br {
                "Não foi possível ler os dados enviados."
            } else {
                "Could not parse the submitted payload."
            };
            if pure_json {
                return Ok(Json(json!({ "message": message }))
                    .into_response()
                    .with_status(StatusCode::BAD_REQUEST));
            }
            if let Some(inertia) = request.inertia() {
                inertia.with_errors(ValidationErrors::new().with("form", message));
            }
            return Ok(redirect_contact());
        }
    };

    let input = extract_input(&body);
    let success_message = if pt_br {
        "Mensagem recebida com sucesso. Obrigado por entrar em contato."
    } else {
        "Your message has been received. Thank you for reaching out."
    };

    // Silent honeypot drop: pretend the submission succeeded with zero DB write
    // and identical HTTP status so bots cannot probe the trap field.
    if !input.website.trim().is_empty() {
        if pure_json {
            return Ok(Json(json!({
                "submitted": true,
                "message": success_message,
            }))
            .into_response()
            .with_status(StatusCode::CREATED));
        }
        flash_message(&request, FlashLevel::Success, success_message);
        return Ok(redirect_contact());
    }

    let validated = match validate_contact_input(&input, pt_br) {
        Ok(data) => data,
        Err(field_errors) => {
            if pure_json {
                let first_message =
                    field_errors
                        .values()
                        .next()
                        .map(String::as_str)
                        .unwrap_or(if pt_br {
                            "Os dados informados são inválidos."
                        } else {
                            "The given data was invalid."
                        });
                let errors_map: BTreeMap<String, Vec<String>> = field_errors
                    .iter()
                    .map(|(k, v)| (k.clone(), vec![v.clone()]))
                    .collect();
                return Ok(Json(json!({
                    "message": first_message,
                    "errors": errors_map,
                }))
                .into_response()
                .with_status(StatusCode::UNPROCESSABLE_ENTITY));
            }
            let mut errors = ValidationErrors::new();
            for (field, message) in field_errors {
                errors.add(field, message);
            }
            if let Some(inertia) = request.inertia() {
                inertia.with_errors(errors);
            }
            return Ok(redirect_contact());
        }
    };

    let config = laravel::config();
    let salt = match config
        .app
        .key
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        Some(key) => key,
        None => {
            tracing::warn!("APP_KEY is unset; contact ip_hash is using a static fallback salt");
            DEFAULT_IP_HASH_SALT
        }
    };
    let ip_hash = hash_client_ip(&request.ip_network(), salt);
    let rate_key = format!("contact:ip:{ip_hash}");

    match rate_limit::attempt(&rate_key, Limit::per_minute(RATE_LIMIT_PER_MINUTE)).await {
        Ok(Ok(_)) => {}
        Ok(Err(too_many)) => {
            let retry_after = std::time::Duration::from(too_many.retry_after())
                .as_secs()
                .max(1)
                .to_string();
            let message = if pt_br {
                "Muitas tentativas de envio. Aguarde um minuto e tente novamente."
            } else {
                "Too many contact attempts. Please wait a minute and try again."
            };
            if pure_json {
                return Ok(Json(json!({
                    "message": message,
                    "errors": { "form": [message] },
                }))
                .into_response()
                .with_status(StatusCode::TOO_MANY_REQUESTS)
                .with_header("retry-after", retry_after));
            }
            if let Some(inertia) = request.inertia() {
                inertia.with_errors(ValidationErrors::new().with("form", message));
            }
            return Ok(redirect_contact().with_header("retry-after", retry_after));
        }
        Err(error) => {
            tracing::error!(error = %error, "contact rate limiter failed");
            let message = if pt_br {
                "Serviço temporariamente indisponível. Tente novamente em instantes."
            } else {
                "Service temporarily unavailable. Please try again shortly."
            };
            if pure_json {
                return Ok(Json(json!({ "message": message }))
                    .into_response()
                    .with_status(StatusCode::SERVICE_UNAVAILABLE));
            }
            flash_message(&request, FlashLevel::Error, message);
            return Ok(redirect_contact());
        }
    }

    let id = Uuid::now_v7();
    let name = validated.name;
    let email = validated.email;
    let subject = validated.subject;
    let message = validated.message;
    let status = "new";

    // Omit RETURNING: `contact_submissions` enforces admin-only SELECT via RLS.
    let insert_result = laravel::db::query!(
        "INSERT INTO contact_submissions (id, name, email, subject, message, ip_hash, status) \
         VALUES ({id}, {name}, {email}, {subject}, {message}, {ip_hash}, {status})"
    )
    .insert()
    .await;

    if let Err(error) = insert_result {
        tracing::error!(error = %error, "failed to store contact submission");
        let error_message = if pt_br {
            "Não foi possível enviar sua mensagem agora. Tente novamente mais tarde."
        } else {
            "We could not submit your message right now. Please try again later."
        };
        if pure_json {
            return Ok(Json(json!({ "message": error_message }))
                .into_response()
                .with_status(StatusCode::INTERNAL_SERVER_ERROR));
        }
        flash_message(&request, FlashLevel::Error, error_message);
        return Ok(redirect_contact());
    }

    if pure_json {
        return Ok(Json(json!({
            "submitted": true,
            "message": success_message,
        }))
        .into_response()
        .with_status(StatusCode::CREATED));
    }

    flash_message(&request, FlashLevel::Success, success_message);
    Ok(redirect_contact())
}

/// Compute a deterministic salted SHA-256 hex hash for a client IP string.
#[must_use]
pub fn hash_client_ip(ip: &str, salt: &str) -> String {
    let mut payload = Vec::with_capacity(salt.len() + 1 + ip.len());
    payload.extend_from_slice(salt.as_bytes());
    payload.push(0);
    payload.extend_from_slice(ip.trim().as_bytes());
    compute_payload_sha256(&payload)
}

/// Strictly validate and normalize contact form input.
///
/// # Errors
///
/// Returns a field-keyed map of localized validation messages.
pub fn validate_contact_input(
    input: &ContactInput,
    pt_br: bool,
) -> Result<ValidatedContact, BTreeMap<String, String>> {
    let mut errors = BTreeMap::new();

    let name = input.name.trim();
    let name_len = name.chars().count();
    if !(NAME_MIN_LEN..=NAME_MAX_LEN).contains(&name_len) || name.chars().any(char::is_control) {
        errors.insert(
            "name".to_owned(),
            if pt_br {
                format!("Informe um nome entre {NAME_MIN_LEN} e {NAME_MAX_LEN} caracteres.")
            } else {
                format!("Please enter a name between {NAME_MIN_LEN} and {NAME_MAX_LEN} characters.")
            },
        );
    }

    let email = input.email.trim().to_ascii_lowercase();
    if !is_valid_email(&email) {
        errors.insert(
            "email".to_owned(),
            if pt_br {
                "Informe um endereço de e-mail válido.".to_owned()
            } else {
                "Please enter a valid email address.".to_owned()
            },
        );
    }

    let subject = input.subject.trim();
    let subject_len = subject.chars().count();
    if !(SUBJECT_MIN_LEN..=SUBJECT_MAX_LEN).contains(&subject_len)
        || subject.chars().any(char::is_control)
    {
        errors.insert(
            "subject".to_owned(),
            if pt_br {
                format!(
                    "Informe um assunto entre {SUBJECT_MIN_LEN} e {SUBJECT_MAX_LEN} caracteres."
                )
            } else {
                format!(
                    "Please enter a subject between {SUBJECT_MIN_LEN} and {SUBJECT_MAX_LEN} characters."
                )
            },
        );
    }

    let message = input.message.trim();
    let message_len = message.chars().count();
    if !(MESSAGE_MIN_LEN..=MESSAGE_MAX_LEN).contains(&message_len)
        || message.chars().any(is_disallowed_message_char)
    {
        errors.insert(
            "message".to_owned(),
            if pt_br {
                format!(
                    "Informe uma mensagem entre {MESSAGE_MIN_LEN} e {MESSAGE_MAX_LEN} caracteres."
                )
            } else {
                format!(
                    "Please enter a message between {MESSAGE_MIN_LEN} and {MESSAGE_MAX_LEN} characters."
                )
            },
        );
    }

    if errors.is_empty() {
        Ok(ValidatedContact {
            name: name.to_owned(),
            email,
            subject: subject.to_owned(),
            message: message.to_owned(),
        })
    } else {
        Err(errors)
    }
}

fn extract_input(body: &Map<String, Value>) -> ContactInput {
    ContactInput {
        name: string_field(body, "name"),
        email: string_field(body, "email"),
        subject: string_field(body, "subject"),
        message: string_field(body, "message"),
        website: string_field(body, HONEYPOT_FIELD),
    }
}

fn string_field(body: &Map<String, Value>, key: &str) -> String {
    body.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn is_valid_email(email: &str) -> bool {
    let len = email.chars().count();
    if !(EMAIL_MIN_LEN..=EMAIL_MAX_LEN).contains(&len) {
        return false;
    }
    if !email.is_ascii()
        || email
            .bytes()
            .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
    {
        return false;
    }
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    if local.is_empty()
        || domain.is_empty()
        || domain.contains('@')
        || local.starts_with('.')
        || local.ends_with('.')
        || local.contains("..")
        || !domain.contains('.')
        || domain.starts_with('.')
        || domain.ends_with('.')
    {
        return false;
    }
    let local_ok = local.bytes().all(|b| {
        b.is_ascii_alphanumeric()
            || matches!(
                b,
                b'!' | b'#'
                    | b'$'
                    | b'%'
                    | b'&'
                    | b'\''
                    | b'*'
                    | b'+'
                    | b'-'
                    | b'/'
                    | b'='
                    | b'?'
                    | b'^'
                    | b'_'
                    | b'`'
                    | b'{'
                    | b'|'
                    | b'}'
                    | b'~'
                    | b'.'
            )
    });
    if !local_ok {
        return false;
    }
    domain.split('.').all(|label| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

fn is_disallowed_message_char(ch: char) -> bool {
    ch.is_control() && !matches!(ch, '\n' | '\r' | '\t')
}

fn wants_pure_json(request: &Request) -> bool {
    request.wants_json() && request.header("x-inertia").is_none()
}

fn flash_message(request: &Request, level: FlashLevel, message: &str) {
    if let Ok(session) = request.session() {
        session.flash(
            "flash",
            FlashMessageDto {
                level,
                message: message.to_owned(),
            },
        );
    }
}

fn redirect_contact() -> Response {
    Redirect::to(CONTACT_ROUTE)
        .status(StatusCode::SEE_OTHER)
        .into_response()
}

fn resolve_locale(request: &Request) -> String {
    let from_actor = request
        .extension::<ActorContext>()
        .map(|actor| actor.locale.locale.clone())
        .unwrap_or_default();
    let from_lang = laravel::lang::locale();
    let from_header = request.preferred_locale();

    [from_actor, from_lang, from_header]
        .into_iter()
        .find(|value| !value.trim().is_empty())
        .unwrap_or_else(|| kit::DEFAULT_LOCALE.to_owned())
}

fn is_pt_br(locale: &str) -> bool {
    let trimmed = locale.trim().to_ascii_lowercase();
    trimmed == "pt" || trimmed.starts_with("pt-") || trimmed.starts_with("pt_")
}

fn resolve_app_name() -> String {
    std::env::var("APP_NAME")
        .ok()
        .filter(|v| !v.trim().is_empty() && !v.chars().any(char::is_control))
        .or_else(|| {
            let config = laravel::config();
            let configured = config.app.name.trim();
            if configured.is_empty() {
                None
            } else {
                Some(configured.to_owned())
            }
        })
        .unwrap_or_else(|| kit::APP_NAME.to_owned())
}

fn resolve_contact_email() -> String {
    std::env::var("LEGAL_CONTACT_EMAIL")
        .ok()
        .filter(|v| !v.trim().is_empty() && !v.chars().any(char::is_control))
        .unwrap_or_else(|| DEFAULT_CONTACT_EMAIL.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_input() -> ContactInput {
        ContactInput {
            name: "  Alex Rivera  ".to_owned(),
            email: "  Alex@Example.COM ".to_owned(),
            subject: "  Partnership question ".to_owned(),
            message: "Hello team,\nI would like to know more about plans.\nThanks!".to_owned(),
            website: String::new(),
        }
    }

    #[test]
    fn valid_input_normalizes_and_passes() {
        let validated = validate_contact_input(&valid_input(), false).expect("should pass");
        assert_eq!(validated.name, "Alex Rivera");
        assert_eq!(validated.email, "alex@example.com");
        assert_eq!(validated.subject, "Partnership question");
        assert!(validated.message.contains('\n'));
    }

    #[test]
    fn validates_bounds_control_chars_and_email_shape() {
        let short = ContactInput {
            name: "A".to_owned(),
            email: "not-an-email".to_owned(),
            subject: "Hi".to_owned(),
            message: "Too short".to_owned(),
            website: String::new(),
        };
        let errors = validate_contact_input(&short, true).expect_err("should fail");
        assert!(errors.contains_key("name"));
        assert!(errors.contains_key("email"));
        assert!(errors.contains_key("subject"));
        assert!(errors.contains_key("message"));
        assert!(errors["email"].contains("e-mail"));

        let long = ContactInput {
            name: "n".repeat(NAME_MAX_LEN + 1),
            email: format!("{}@example.com", "a".repeat(EMAIL_MAX_LEN)),
            subject: "s".repeat(SUBJECT_MAX_LEN + 1),
            message: "m".repeat(MESSAGE_MAX_LEN + 1),
            website: String::new(),
        };
        let errors = validate_contact_input(&long, false).expect_err("should fail");
        assert_eq!(errors.len(), 4);

        let control = ContactInput {
            name: "Alex\0Rivera".to_owned(),
            email: "a@b..".to_owned(),
            subject: "Hello\nthere".to_owned(),
            message: "Valid length message with \0 nul byte".to_owned(),
            website: String::new(),
        };
        let errors = validate_contact_input(&control, false).expect_err("should fail");
        assert_eq!(errors.len(), 4);
    }

    #[test]
    fn rejects_malformed_email_variants() {
        for bad in [
            "",
            "a@b",
            "@example.com",
            "user@",
            "user@@example.com",
            "user@.example.com",
            "user@example.com.",
            "user@example..com",
            "user name@example.com",
            ".user@example.com",
            "user.@example.com",
            "user..name@example.com",
            "user@-example.com",
            "user@example-.com",
            "a,b@example.com",
            "\"x\"@example.com",
            "a<b@example.com",
            "a>b@example.com",
            "a;b@example.com",
            "a:b@example.com",
            "a(b)@example.com",
            "a[b]@example.com",
            "a\\b@example.com",
            "user@exam_ple.com",
        ] {
            assert!(!is_valid_email(bad), "email should fail: {bad:?}");
        }
        assert!(is_valid_email("user+tag@sub.example.com"));
    }

    #[test]
    fn hash_client_ip_is_stable_salted_and_64_hex_chars() {
        let h1 = hash_client_ip("203.0.113.10", "salt-a");
        let h2 = hash_client_ip(" 203.0.113.10 ", "salt-a");
        let h3 = hash_client_ip("203.0.113.10", "salt-b");
        assert_eq!(h1, h2);
        assert_ne!(h1, h3);
        assert_eq!(h1.len(), 64);
        assert!(
            h1.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        );
    }

    #[test]
    fn honeypot_field_constant_and_rate_limit_constant_match_contract() {
        assert_eq!(HONEYPOT_FIELD, "website");
        assert_eq!(RATE_LIMIT_PER_MINUTE, 5);
    }
}
