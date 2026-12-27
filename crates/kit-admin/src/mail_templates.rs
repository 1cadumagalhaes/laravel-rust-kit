//! Platform-managed email templates: built-in EN/`pt-BR` defaults, XSS-proof
//! markdown rendering, DTOs, service operations, runtime resolution, and HTTP
//! handlers for `/admin/mail*`.

use std::collections::{BTreeMap, BTreeSet};

use kit_core::i18n::IsoDateTime;
use kit_core::inertia::InertiaPage;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;

use crate::error::AdminError;

/// Permission required to list and preview platform email templates.
pub const PERM_MAIL_READ: &str = "admin.mail.read";

/// Permission required to update templates and send test emails.
pub const PERM_MAIL_MANAGE: &str = "admin.mail.manage";

/// Audit action recorded when an email template override is inserted or updated.
pub const AUDIT_ACTION_MAIL_TEMPLATE_UPDATED: &str = "admin.mail_template.updated";

/// Audit action recorded when a test email is dispatched.
pub const AUDIT_ACTION_MAIL_TEMPLATE_TEST_SENT: &str = "admin.mail_template.test_sent";

/// Supported template keys in canonical display order.
pub const SUPPORTED_TEMPLATE_KEYS: [&str; 5] = [
    "welcome",
    "verify_email",
    "password_reset",
    "magic_link",
    "pwyw_delivery",
];

/// Supported locales in canonical display order.
pub const SUPPORTED_LOCALES: [&str; 2] = ["en", "pt-BR"];

/// Superset of every variable allowed across all built-in templates.
pub const ALL_ALLOWED_VARIABLES: [&str; 7] = [
    "app_name",
    "user_name",
    "action_url",
    "plan_name",
    "amount_display",
    "expires_in",
    "support_email",
];

const MAX_SUBJECT_LEN: usize = 200;
const MAX_BODY_MARKDOWN_LEN: usize = 32_768;

/// TypeScript filenames exported by mail-template DTOs.
pub const MAIL_TEMPLATE_TYPE_FILES: [&str; 4] = [
    "AdminMailPageProps.ts",
    "EmailTemplateDto.ts",
    "EmailTemplatePreviewDto.ts",
    "SendTestEmailResultDto.ts",
];

const WELCOME_VARS: &[&str] = &["app_name", "user_name", "action_url", "support_email"];
const AUTH_LINK_VARS: &[&str] = &[
    "app_name",
    "user_name",
    "action_url",
    "expires_in",
    "support_email",
];
const PWYW_VARS: &[&str] = &[
    "app_name",
    "user_name",
    "action_url",
    "plan_name",
    "amount_display",
    "support_email",
];

/// A built-in default template definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DefaultEmailTemplate {
    /// Canonical template key.
    pub template_key: &'static str,
    /// Canonical locale (`en` or `pt-BR`).
    pub locale: &'static str,
    /// Default subject line.
    pub subject: &'static str,
    /// Default markdown body.
    pub body_markdown: &'static str,
    /// Allowed placeholder names for this template key.
    pub allowed_variables: &'static [&'static str],
}

const BUILTIN_DEFAULTS: [DefaultEmailTemplate; 10] = [
    DefaultEmailTemplate {
        template_key: "welcome",
        locale: "en",
        subject: "Welcome to {{app_name}}",
        body_markdown: "# Welcome to {{app_name}}\n\nHi {{user_name}},\n\nYour account is ready. Open your workspace to get started:\n\n[button:Open {{app_name}}]({{action_url}})\n\n---\n\n> If you need help, reply to this email or write to {{support_email}}.",
        allowed_variables: WELCOME_VARS,
    },
    DefaultEmailTemplate {
        template_key: "welcome",
        locale: "pt-BR",
        subject: "Boas-vindas ao {{app_name}}",
        body_markdown: "# Boas-vindas ao {{app_name}}\n\nOlá, {{user_name}},\n\nSua conta já está pronta. Acesse seu espaço para começar:\n\n[button:Abrir {{app_name}}]({{action_url}})\n\n---\n\n> Se você precisar de ajuda, fale com {{support_email}}.",
        allowed_variables: WELCOME_VARS,
    },
    DefaultEmailTemplate {
        template_key: "verify_email",
        locale: "en",
        subject: "Verify your email for {{app_name}}",
        body_markdown: "## Confirm your email address\n\nHi {{user_name}},\n\nPlease verify your email address for **{{app_name}}** by clicking the button below:\n\n[button:Verify email]({{action_url}})\n\n> This link expires in {{expires_in}}.\n\n---\n\nIf you did not create an account, you can ignore this message or contact {{support_email}}.",
        allowed_variables: AUTH_LINK_VARS,
    },
    DefaultEmailTemplate {
        template_key: "verify_email",
        locale: "pt-BR",
        subject: "Confirme seu e-mail no {{app_name}}",
        body_markdown: "## Confirme seu endereço de e-mail\n\nOlá, {{user_name}},\n\nConfirme seu endereço de e-mail no **{{app_name}}** usando o botão abaixo:\n\n[button:Confirmar e-mail]({{action_url}})\n\n> Este link expira em {{expires_in}}.\n\n---\n\nSe você não criou uma conta, pode ignorar esta mensagem ou escrever para {{support_email}}.",
        allowed_variables: AUTH_LINK_VARS,
    },
    DefaultEmailTemplate {
        template_key: "password_reset",
        locale: "en",
        subject: "Reset your {{app_name}} password",
        body_markdown: "## Reset your password\n\nHi {{user_name}},\n\nWe received a request to reset your **{{app_name}}** password.\n\n[button:Reset password]({{action_url}})\n\n> This link expires in {{expires_in}}.\n\n---\n\nIf you did not ask for this, you can safely ignore this email or contact {{support_email}}.",
        allowed_variables: AUTH_LINK_VARS,
    },
    DefaultEmailTemplate {
        template_key: "password_reset",
        locale: "pt-BR",
        subject: "Redefina sua senha no {{app_name}}",
        body_markdown: "## Redefina sua senha\n\nOlá, {{user_name}},\n\nRecebemos um pedido para redefinir sua senha no **{{app_name}}**.\n\n[button:Redefinir senha]({{action_url}})\n\n> Este link expira em {{expires_in}}.\n\n---\n\nSe você não fez este pedido, pode ignorar este e-mail ou falar com {{support_email}}.",
        allowed_variables: AUTH_LINK_VARS,
    },
    DefaultEmailTemplate {
        template_key: "magic_link",
        locale: "en",
        subject: "Your sign-in link for {{app_name}}",
        body_markdown: "## Sign in to {{app_name}}\n\nHi {{user_name}},\n\nUse the button below to sign in without a password:\n\n[button:Sign in]({{action_url}})\n\n> This link expires in {{expires_in}}.\n\n---\n\nIf you did not request it, ignore this email or reach out to {{support_email}}.",
        allowed_variables: AUTH_LINK_VARS,
    },
    DefaultEmailTemplate {
        template_key: "magic_link",
        locale: "pt-BR",
        subject: "Seu link de acesso ao {{app_name}}",
        body_markdown: "## Acesse o {{app_name}}\n\nOlá, {{user_name}},\n\nUse o botão abaixo para entrar sem senha:\n\n[button:Entrar agora]({{action_url}})\n\n> Este link expira em {{expires_in}}.\n\n---\n\nSe você não solicitou este link, ignore este e-mail ou fale com {{support_email}}.",
        allowed_variables: AUTH_LINK_VARS,
    },
    DefaultEmailTemplate {
        template_key: "pwyw_delivery",
        locale: "en",
        subject: "Your {{plan_name}} access from {{app_name}}",
        body_markdown: "# Thank you, {{user_name}}!\n\nWe received your contribution of **{{amount_display}}** for **{{plan_name}}**.\n\n[button:Download your copy]({{action_url}})\n\n---\n\n> Questions about your access? Reply to {{support_email}}.",
        allowed_variables: PWYW_VARS,
    },
    DefaultEmailTemplate {
        template_key: "pwyw_delivery",
        locale: "pt-BR",
        subject: "Seu acesso a {{plan_name}} no {{app_name}}",
        body_markdown: "# Obrigado, {{user_name}}!\n\nRecebemos sua contribuição de **{{amount_display}}** para **{{plan_name}}**.\n\n[button:Acessar sua cópia]({{action_url}})\n\n---\n\n> Se você tiver dúvidas sobre o seu acesso, escreva para {{support_email}}.",
        allowed_variables: PWYW_VARS,
    },
];

/// Return all 10 built-in defaults (5 template keys × 2 locales).
#[must_use]
pub fn builtin_defaults() -> &'static [DefaultEmailTemplate] {
    &BUILTIN_DEFAULTS
}

/// Normalize a raw locale tag to a supported canonical locale.
#[must_use]
pub fn normalize_locale(raw: &str) -> Option<&'static str> {
    let normalized = raw.trim().to_ascii_lowercase().replace('_', "-");
    match normalized.as_str() {
        "en" | "en-us" | "en-gb" => Some("en"),
        "pt" | "pt-br" => Some("pt-BR"),
        _ => None,
    }
}

/// Allowed variables for a supported template key.
#[must_use]
pub fn allowed_variables_for(template_key: &str) -> Option<&'static [&'static str]> {
    match template_key.trim() {
        "welcome" => Some(WELCOME_VARS),
        "verify_email" | "password_reset" | "magic_link" => Some(AUTH_LINK_VARS),
        "pwyw_delivery" => Some(PWYW_VARS),
        _ => None,
    }
}

/// Look up the built-in default template for `(template_key, locale)`.
#[must_use]
pub fn builtin_default(template_key: &str, locale: &str) -> Option<&'static DefaultEmailTemplate> {
    let key = template_key.trim();
    let canonical_locale = normalize_locale(locale)?;
    BUILTIN_DEFAULTS
        .iter()
        .find(|entry| entry.template_key == key && entry.locale == canonical_locale)
}

/// Build realistic sample variables for previewing or test-sending a template.
#[must_use]
pub fn sample_variables_for(template_key: &str, locale: &str) -> BTreeMap<String, String> {
    let canonical_locale = normalize_locale(locale).unwrap_or("en");
    let mut vars = BTreeMap::new();
    let is_pt = canonical_locale == "pt-BR";

    let Some(allowed) = allowed_variables_for(template_key) else {
        return vars;
    };

    for &name in allowed {
        let value = match name {
            "app_name" => "Kit App",
            "user_name" => {
                if is_pt {
                    "Ana Silva"
                } else {
                    "Ada Lovelace"
                }
            }
            "action_url" => "https://app.example.test/action?token=sample-token",
            "plan_name" => "Kit Pro",
            "amount_display" => {
                if is_pt {
                    "R$ 49,00"
                } else {
                    "$19.00"
                }
            }
            "expires_in" => {
                if is_pt {
                    "30 minutos"
                } else {
                    "30 minutes"
                }
            }
            "support_email" => "support@example.test",
            _ => continue,
        };
        vars.insert(name.to_owned(), value.to_owned());
    }
    vars
}

// ---------------------------------------------------------------------------
// DTOs and inputs
// ---------------------------------------------------------------------------

/// A single email template (custom override or built-in default).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "EmailTemplateDto.ts")]
pub struct EmailTemplateDto {
    /// Override row UUID, or `None` when representing a built-in default.
    pub id: Option<Uuid>,
    /// Canonical template key.
    pub template_key: String,
    /// Canonical locale (`en` or `pt-BR`).
    pub locale: String,
    /// Subject template string.
    pub subject: String,
    /// Markdown body template string.
    pub body_markdown: String,
    /// Whether the custom override is active for runtime resolution.
    pub enabled: bool,
    /// Whether this entry comes from a database override rather than defaults.
    pub is_custom: bool,
    /// Allowed placeholder names for this template key.
    pub allowed_variables: Vec<String>,
    /// Last administrator who updated the custom override.
    pub updated_by: Option<Uuid>,
    /// Timestamp of the last update to the custom override.
    pub updated_at: Option<IsoDateTime>,
}

/// Rendered preview of an email template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "EmailTemplatePreviewDto.ts")]
pub struct EmailTemplatePreviewDto {
    /// Canonical template key.
    pub template_key: String,
    /// Canonical locale.
    pub locale: String,
    /// Rendered, CRLF-stripped subject line.
    pub subject: String,
    /// Rendered, XSS-safe HTML body.
    pub html: String,
    /// Rendered plain-text body.
    pub text: String,
    /// Allowed placeholder names for this template key.
    pub allowed_variables: Vec<String>,
    /// Sorted, deduplicated unknown placeholder names found in the input.
    pub unknown_variables: Vec<String>,
}

/// Props for the `Admin/Mail` Inertia page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "AdminMailPageProps.ts")]
pub struct AdminMailPageProps {
    /// Merged list of all built-in defaults and persisted overrides.
    pub templates: Vec<EmailTemplateDto>,
    /// Canonical list of supported template keys.
    pub supported_keys: Vec<String>,
    /// Canonical list of supported locales.
    pub supported_locales: Vec<String>,
}

impl InertiaPage for AdminMailPageProps {
    const COMPONENT: &'static str = "Admin/Mail";
}

/// Result of dispatching a test email.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "SendTestEmailResultDto.ts")]
pub struct SendTestEmailResultDto {
    /// Recipient address that received the test email.
    pub to: String,
    /// Canonical template key.
    pub template_key: String,
    /// Canonical locale.
    pub locale: String,
    /// Rendered subject line actually sent.
    pub subject: String,
    /// Transport-assigned message identifier, when available.
    pub message_id: Option<String>,
}

/// Input payload for creating or updating a template override.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertEmailTemplateInput {
    /// Canonical template key.
    #[serde(alias = "template_key")]
    pub template_key: String,
    /// Locale tag (normalized to `en` or `pt-BR`).
    pub locale: String,
    /// Subject template string.
    pub subject: String,
    /// Markdown body template string.
    #[serde(alias = "body_markdown")]
    pub body_markdown: String,
    /// Whether the override is enabled (defaults to `true`).
    pub enabled: Option<bool>,
}

/// Input payload for previewing a template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewEmailTemplateInput {
    /// Canonical template key.
    #[serde(alias = "template_key")]
    pub template_key: String,
    /// Locale tag (normalized to `en` or `pt-BR`).
    pub locale: String,
    /// Optional subject override; falls back to the built-in default when omitted.
    pub subject: Option<String>,
    /// Optional markdown body override; falls back to the built-in default when omitted.
    #[serde(alias = "body_markdown")]
    pub body_markdown: Option<String>,
    /// Optional variable map; falls back to [`sample_variables_for`] when omitted.
    #[serde(alias = "sample_variables", alias = "sampleVariables")]
    pub variables: Option<BTreeMap<String, String>>,
}

/// Input payload for sending a test email.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SendTestEmailInput {
    /// Destination email address.
    pub to: String,
    /// Canonical template key.
    #[serde(alias = "template_key")]
    pub template_key: String,
    /// Locale tag (normalized to `en` or `pt-BR`).
    pub locale: String,
    /// Optional subject override; falls back to stored override or built-in default.
    pub subject: Option<String>,
    /// Optional markdown body override; falls back to stored override or built-in default.
    #[serde(alias = "body_markdown")]
    pub body_markdown: Option<String>,
    /// Optional variable map; falls back to [`sample_variables_for`] when omitted.
    #[serde(alias = "sample_variables", alias = "sampleVariables")]
    pub variables: Option<BTreeMap<String, String>>,
}

// ---------------------------------------------------------------------------
// Safe XSS-proof markdown renderer
// ---------------------------------------------------------------------------

/// Output of rendering an email template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedEmail {
    /// Interpolated subject with `\r`, `\n`, and all control characters stripped.
    pub subject: String,
    /// Safe HTML body.
    pub html: String,
    /// Plain-text body.
    pub text: String,
    /// Sorted, deduplicated unknown placeholders referenced by subject or body.
    pub unknown_variables: Vec<String>,
}

/// Escape HTML special characters (`&`, `<`, `>`, `"`, `'`).
#[must_use]
pub fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Validate a URL for use in `<a href>` and plain-text links.
///
/// Rejects empty strings, any control character or whitespace, quotes, angle
/// brackets, and any scheme other than case-insensitive `https://`, `http://`,
/// or `mailto:` followed by a non-empty target.
#[must_use]
pub fn sanitize_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace() || matches!(ch, '"' | '\'' | '<' | '>'))
    {
        return None;
    }

    let lower = trimmed.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
        .or_else(|| lower.strip_prefix("mailto:"))?;

    if rest.is_empty() {
        return None;
    }
    Some(trimmed.to_owned())
}

/// Scan `subject` and `body_markdown` for `{{var}}` placeholders outside the
/// allowed variable set for `template_key`.
///
/// # Errors
///
/// Returns [`AdminError::InvalidInput`] if `template_key` is unsupported.
pub fn find_unknown_variables(
    template_key: &str,
    subject: &str,
    body_markdown: &str,
) -> Result<Vec<String>, AdminError> {
    let allowed = allowed_variables_for(template_key).ok_or_else(|| {
        AdminError::InvalidInput(format!("unsupported template key `{template_key}`"))
    })?;
    let allowed_set: BTreeSet<&str> = allowed.iter().copied().collect();

    let mut unknown = BTreeSet::new();
    for source in [subject, body_markdown] {
        for name in extract_placeholders(source) {
            if !allowed_set.contains(name.as_str()) {
                unknown.insert(name);
            }
        }
    }
    Ok(unknown.into_iter().collect())
}

/// Render a template's subject, safe HTML, and plain text without ever
/// re-parsing markdown or HTML inside interpolated variable values.
///
/// # Errors
///
/// Returns [`AdminError::InvalidInput`] if `template_key` is unsupported.
pub fn render_template(
    template_key: &str,
    subject: &str,
    body_markdown: &str,
    variables: &BTreeMap<String, String>,
) -> Result<RenderedEmail, AdminError> {
    let unknown_variables = find_unknown_variables(template_key, subject, body_markdown)?;

    let raw_subject = interpolate_raw(subject, variables);
    let clean_subject: String = raw_subject
        .chars()
        .filter(|ch| !ch.is_control() && !matches!(ch, '\u{2028}' | '\u{2029}'))
        .collect::<String>()
        .trim()
        .to_owned();

    let (body_html, text) = render_markdown_body(body_markdown, variables);
    let html = wrap_transactional_html(&body_html, variables);

    Ok(RenderedEmail {
        subject: clean_subject,
        html,
        text,
        unknown_variables,
    })
}

fn wrap_transactional_html(body_html: &str, variables: &BTreeMap<String, String>) -> String {
    let header_row = variables
        .get("app_name")
        .map(String::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|name| {
            format!(
                "<tr><td style=\"padding:20px 28px;border-bottom:1px solid #f4f4f5;\"><span style=\"font-size:14px;font-weight:600;letter-spacing:-0.01em;color:#18181b;\">{}</span></td></tr>",
                escape_html(name)
            )
        })
        .unwrap_or_default();

    let footer_row = variables
        .get("support_email")
        .map(String::as_str)
        .map(str::trim)
        .filter(|email| !email.is_empty())
        .map(|email| {
            format!(
                "<tr><td style=\"padding:16px 28px;background:#fafafa;border-top:1px solid #f4f4f5;\"><span style=\"font-size:12px;line-height:1.5;color:#71717a;\">{}</span></td></tr>",
                escape_html(email)
            )
        })
        .unwrap_or_default();

    format!(
        "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n<style>\nbody{{margin:0;padding:0;background:#f4f4f5;color:#18181b;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,Helvetica,Arial,sans-serif;-webkit-font-smoothing:antialiased;}}\n.email-wrap{{width:100%;background:#f4f4f5;}}\n.email-pad{{padding:32px 16px;}}\n.email-card{{width:100%;max-width:560px;background:#ffffff;border:1px solid #e4e4e7;border-radius:12px;overflow:hidden;border-collapse:separate;border-spacing:0;}}\n.email-body{{padding:28px;font-size:15px;line-height:1.6;color:#27272a;}}\n.email-body h1{{margin:0 0 16px;font-size:22px;line-height:1.3;font-weight:700;letter-spacing:-0.02em;color:#18181b;}}\n.email-body h2{{margin:0 0 14px;font-size:19px;line-height:1.35;font-weight:600;letter-spacing:-0.015em;color:#18181b;}}\n.email-body h3{{margin:20px 0 10px;font-size:16px;line-height:1.4;font-weight:600;color:#18181b;}}\n.email-body p{{margin:0 0 14px;font-size:15px;line-height:1.6;color:#27272a;}}\n.email-body p:last-child{{margin-bottom:0;}}\n.email-body ul{{margin:0 0 16px;padding-left:20px;color:#27272a;}}\n.email-body li{{margin:0 0 6px;font-size:15px;line-height:1.55;}}\n.email-body code{{padding:2px 6px;border-radius:4px;background:#f4f4f5;color:#18181b;font-family:ui-monospace,SFMono-Regular,Menlo,Monaco,Consolas,monospace;font-size:13px;}}\n.email-body a{{color:#18181b;text-decoration:underline;text-underline-offset:2px;}}\n.email-body blockquote{{margin:18px 0;padding:12px 16px;border-left:3px solid #18181b;background:#f4f4f5;border-radius:0 6px 6px 0;color:#3f3f46;font-size:14px;line-height:1.55;}}\n.email-body hr{{border:0;border-top:1px solid #e4e4e7;margin:24px 0;}}\n@media only screen and (max-width:600px){{.email-pad{{padding:16px 12px;}}.email-body{{padding:22px 20px;}}}}\n</style>\n</head>\n<body style=\"margin:0;padding:0;background:#f4f4f5;color:#18181b;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,Helvetica,Arial,sans-serif;\">\n<table role=\"presentation\" class=\"email-wrap\" width=\"100%\" cellspacing=\"0\" cellpadding=\"0\" border=\"0\" style=\"width:100%;background:#f4f4f5;\">\n<tr><td class=\"email-pad\" align=\"center\" style=\"padding:32px 16px;\">\n<table role=\"presentation\" class=\"email-card\" width=\"100%\" cellspacing=\"0\" cellpadding=\"0\" border=\"0\" style=\"width:100%;max-width:560px;background:#ffffff;border:1px solid #e4e4e7;border-radius:12px;overflow:hidden;border-collapse:separate;border-spacing:0;\">\n{header_row}<tr><td class=\"email-body\" style=\"padding:28px;font-size:15px;line-height:1.6;color:#27272a;\">\n{body_html}\n</td></tr>{footer_row}\n</table>\n</td></tr>\n</table>\n</body>\n</html>"
    )
}

fn extract_placeholders(input: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = input;
    while let Some(start) = rest.find("{{") {
        let after_open = &rest[start + 2..];
        let Some(end) = after_open.find("}}") else {
            break;
        };
        let candidate = after_open[..end].trim();
        if !candidate.is_empty() && !candidate.contains('{') {
            found.push(candidate.to_owned());
        }
        rest = &after_open[end + 2..];
    }
    found
}

fn interpolate_raw(input: &str, variables: &BTreeMap<String, String>) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after_open = &rest[start + 2..];
        let Some(end) = after_open.find("}}") else {
            out.push_str(&rest[start..]);
            return out;
        };
        let name = after_open[..end].trim();
        if let Some(value) = variables.get(name) {
            out.push_str(value);
        } else {
            out.push_str("{{");
            out.push_str(&after_open[..end]);
            out.push_str("}}");
        }
        rest = &after_open[end + 2..];
    }
    out.push_str(rest);
    out
}

fn interpolate_leaf(input: &str, variables: &BTreeMap<String, String>) -> (String, String) {
    let mut html = String::with_capacity(input.len());
    let mut text = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("{{") {
        let literal = &rest[..start];
        html.push_str(&escape_html(literal));
        text.push_str(literal);

        let after_open = &rest[start + 2..];
        let Some(end) = after_open.find("}}") else {
            let tail = &rest[start..];
            html.push_str(&escape_html(tail));
            text.push_str(tail);
            return (html, text);
        };
        let name = after_open[..end].trim();
        if let Some(value) = variables.get(name) {
            html.push_str(&escape_html(value));
            text.push_str(value);
        } else {
            let token = &rest[start..start + 2 + end + 2];
            html.push_str(&escape_html(token));
            text.push_str(token);
        }
        rest = &after_open[end + 2..];
    }
    html.push_str(&escape_html(rest));
    text.push_str(rest);
    (html, text)
}

fn render_markdown_body(body: &str, variables: &BTreeMap<String, String>) -> (String, String) {
    let normalized = body.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();

    let mut html_blocks = Vec::new();
    let mut text_blocks = Vec::new();
    let mut idx = 0;

    while idx < lines.len() {
        let trimmed = lines[idx].trim();
        if trimmed.is_empty() {
            idx += 1;
            continue;
        }

        if parse_divider(trimmed) {
            html_blocks
                .push("<hr style=\"border:0;border-top:1px solid #e4e4e7;margin:24px 0;\">".to_owned());
            text_blocks.push("---".to_owned());
            idx += 1;
            continue;
        }

        if let Some((label, url)) = parse_cta_button(trimmed) {
            let (label_html, label_text) = interpolate_leaf(label, variables);
            if let Some(safe_url) = resolve_safe_url(url, variables) {
                html_blocks.push(format!(
                    "<table role=\"presentation\" cellspacing=\"0\" cellpadding=\"0\" border=\"0\" style=\"margin:22px 0;\"><tr><td style=\"border-radius:8px;background:#18181b;\"><a href=\"{}\" rel=\"noopener noreferrer\" style=\"display:inline-block;padding:12px 22px;color:#ffffff;font-size:14px;font-weight:600;text-decoration:none;border-radius:8px;\">{}</a></td></tr></table>",
                    escape_html(&safe_url),
                    label_html,
                ));
                text_blocks.push(format!("{label_text} ({safe_url})"));
            } else {
                html_blocks.push(format!("<p>{label_html}</p>"));
                text_blocks.push(label_text);
            }
            idx += 1;
            continue;
        }

        if parse_blockquote_line(trimmed).is_some() {
            let mut quote_html = Vec::new();
            let mut quote_text = Vec::new();
            while idx < lines.len() {
                let Some(quote_content) = parse_blockquote_line(lines[idx].trim()) else {
                    break;
                };
                let (line_html, line_text) = render_inline(quote_content, variables);
                quote_html.push(line_html);
                if line_text.is_empty() {
                    quote_text.push(">".to_owned());
                } else {
                    quote_text.push(format!("> {line_text}"));
                }
                idx += 1;
            }
            html_blocks.push(format!(
                "<blockquote style=\"margin:18px 0;padding:12px 16px;border-left:3px solid #18181b;background:#f4f4f5;border-radius:0 6px 6px 0;color:#3f3f46;\">{}</blockquote>",
                quote_html.join("<br>")
            ));
            text_blocks.push(quote_text.join("\n"));
            continue;
        }

        if let Some((level, content)) = parse_heading(trimmed) {
            let (content_html, content_text) = render_inline(content, variables);
            html_blocks.push(format!("<h{level}>{content_html}</h{level}>"));
            text_blocks.push(content_text);
            idx += 1;
            continue;
        }

        if parse_list_item(trimmed).is_some() {
            let mut items_html = Vec::new();
            let mut items_text = Vec::new();
            while idx < lines.len() {
                let Some(item_content) = parse_list_item(lines[idx].trim()) else {
                    break;
                };
                let (item_html, item_text) = render_inline(item_content, variables);
                items_html.push(format!("<li>{item_html}</li>"));
                items_text.push(format!("- {item_text}"));
                idx += 1;
            }
            html_blocks.push(format!("<ul>\n{}\n</ul>", items_html.join("\n")));
            text_blocks.push(items_text.join("\n"));
            continue;
        }

        let mut para_html = Vec::new();
        let mut para_text = Vec::new();
        while idx < lines.len() {
            let current = lines[idx].trim();
            if current.is_empty()
                || parse_divider(current)
                || parse_cta_button(current).is_some()
                || parse_blockquote_line(current).is_some()
                || parse_heading(current).is_some()
                || parse_list_item(current).is_some()
            {
                break;
            }
            let (line_html, line_text) = render_inline(current, variables);
            para_html.push(line_html);
            para_text.push(line_text);
            idx += 1;
        }
        html_blocks.push(format!("<p>{}</p>", para_html.join("<br>")));
        text_blocks.push(para_text.join("\n"));
    }

    (html_blocks.join("\n"), text_blocks.join("\n\n"))
}

fn parse_divider(trimmed: &str) -> bool {
    trimmed == "---" || trimmed == "***"
}

fn parse_blockquote_line(trimmed: &str) -> Option<&str> {
    trimmed
        .strip_prefix("> ")
        .or_else(|| trimmed.strip_prefix('>'))
        .map(str::trim)
}

fn parse_cta_button(trimmed: &str) -> Option<(&str, &str)> {
    let (raw_label, url, consumed) = parse_markdown_link(trimmed)?;
    if consumed != trimmed.len() {
        return None;
    }
    let label = raw_label.strip_prefix("button:")?.trim();
    if label.is_empty() {
        return None;
    }
    Some((label, url))
}

fn resolve_safe_url(raw_url: &str, variables: &BTreeMap<String, String>) -> Option<String> {
    let resolved_url = interpolate_raw(raw_url, variables);
    // Check raw url for leading/trailing whitespace before trimming so
    // `" javascript:..."` or `" https://..."` is neutralized properly.
    if resolved_url.chars().any(char::is_control)
        || resolved_url.starts_with(char::is_whitespace)
        || resolved_url.ends_with(char::is_whitespace)
    {
        None
    } else {
        sanitize_url(&resolved_url)
    }
}

fn parse_heading(trimmed: &str) -> Option<(u8, &str)> {
    if let Some(rest) = trimmed.strip_prefix("### ") {
        Some((3, rest.trim()))
    } else if let Some(rest) = trimmed.strip_prefix("## ") {
        Some((2, rest.trim()))
    } else if let Some(rest) = trimmed.strip_prefix("# ") {
        Some((1, rest.trim()))
    } else {
        None
    }
}

fn parse_list_item(trimmed: &str) -> Option<&str> {
    if let Some(rest) = trimmed.strip_prefix("- ") {
        Some(rest.trim())
    } else if let Some(rest) = trimmed.strip_prefix("* ") {
        Some(rest.trim())
    } else {
        None
    }
}

fn render_inline(input: &str, variables: &BTreeMap<String, String>) -> (String, String) {
    let mut html = String::with_capacity(input.len());
    let mut text = String::with_capacity(input.len());
    let mut pos = 0;

    while pos < input.len() {
        let rest = &input[pos..];

        // Avoid splitting inside a `{{variable}}` placeholder when scanning for
        // inline markdown delimiters.
        if rest.starts_with("{{")
            && let Some(end) = rest[2..].find("}}")
        {
            let token = &rest[..2 + end + 2];
            let (tok_html, tok_text) = interpolate_leaf(token, variables);
            html.push_str(&tok_html);
            text.push_str(&tok_text);
            pos += token.len();
            continue;
        }

        if let Some((label, url, consumed)) = parse_markdown_link(rest) {
            let (label_html, label_text) = interpolate_leaf(label, variables);
            if let Some(safe_url) = resolve_safe_url(url, variables) {
                html.push_str("<a href=\"");
                html.push_str(&escape_html(&safe_url));
                html.push_str("\" rel=\"noopener noreferrer\">");
                html.push_str(&label_html);
                html.push_str("</a>");
                text.push_str(&label_text);
                text.push_str(" (");
                text.push_str(&safe_url);
                text.push(')');
            } else {
                html.push_str(&label_html);
                text.push_str(&label_text);
            }
            pos += consumed;
            continue;
        }

        if let Some(after) = rest.strip_prefix('`')
            && let Some(end) = after.find('`')
        {
            let (inner_html, inner_text) = interpolate_leaf(&after[..end], variables);
            html.push_str("<code>");
            html.push_str(&inner_html);
            html.push_str("</code>");
            text.push_str(&inner_text);
            pos += end + 2;
            continue;
        }

        if let Some(after) = rest.strip_prefix("**")
            && let Some(end) = after.find("**")
            && end > 0
        {
            let (inner_html, inner_text) = render_inline(&after[..end], variables);
            html.push_str("<strong>");
            html.push_str(&inner_html);
            html.push_str("</strong>");
            text.push_str(&inner_text);
            pos += end + 4;
            continue;
        }

        if let Some(after) = rest.strip_prefix('*')
            && !after.starts_with('*')
            && let Some(end) = after.find('*')
            && end > 0
        {
            let (inner_html, inner_text) = render_inline(&after[..end], variables);
            html.push_str("<em>");
            html.push_str(&inner_html);
            html.push_str("</em>");
            text.push_str(&inner_text);
            pos += end + 2;
            continue;
        }

        let Some(ch) = rest.chars().next() else {
            break;
        };
        let mut buf = [0_u8; 4];
        let slice = ch.encode_utf8(&mut buf);
        html.push_str(&escape_html(slice));
        text.push(ch);
        pos += ch.len_utf8();
    }

    (html, text)
}

fn parse_markdown_link(input: &str) -> Option<(&str, &str, usize)> {
    let after_open = input.strip_prefix('[')?;
    let label_end = after_open.find("](")?;
    let label = &after_open[..label_end];
    let after_mid = &after_open[label_end + 2..];

    let mut depth = 0_usize;
    let mut url_end = None;
    for (idx, ch) in after_mid.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                if depth == 0 {
                    url_end = Some(idx);
                    break;
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    let end = url_end?;
    let url = &after_mid[..end];
    let consumed = 1 + label_end + 2 + end + 1;
    Some((label, url, consumed))
}

// ---------------------------------------------------------------------------
// Validation helpers
// ---------------------------------------------------------------------------

fn validate_key_and_locale(
    template_key: &str,
    locale: &str,
) -> Result<(&'static str, &'static str), AdminError> {
    let key = SUPPORTED_TEMPLATE_KEYS
        .iter()
        .copied()
        .find(|candidate| *candidate == template_key.trim())
        .ok_or_else(|| {
            AdminError::InvalidInput(format!("unsupported template key `{template_key}`"))
        })?;
    let canonical_locale = normalize_locale(locale)
        .ok_or_else(|| AdminError::InvalidInput(format!("unsupported locale `{locale}`")))?;
    Ok((key, canonical_locale))
}

fn validate_subject(subject: &str) -> Result<String, AdminError> {
    let trimmed = subject.trim();
    if trimmed.is_empty() {
        return Err(AdminError::InvalidInput(
            "subject must not be empty".to_owned(),
        ));
    }
    if trimmed.chars().count() > MAX_SUBJECT_LEN {
        return Err(AdminError::InvalidInput(format!(
            "subject must be at most {MAX_SUBJECT_LEN} characters"
        )));
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_control() || matches!(ch, '\u{2028}' | '\u{2029}'))
    {
        return Err(AdminError::InvalidInput(
            "subject must not contain control characters".to_owned(),
        ));
    }
    Ok(trimmed.to_owned())
}

fn validate_body_markdown(body: &str) -> Result<String, AdminError> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return Err(AdminError::InvalidInput(
            "bodyMarkdown must not be empty".to_owned(),
        ));
    }
    if trimmed.chars().count() > MAX_BODY_MARKDOWN_LEN {
        return Err(AdminError::InvalidInput(format!(
            "bodyMarkdown must be at most {MAX_BODY_MARKDOWN_LEN} characters"
        )));
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
    {
        return Err(AdminError::InvalidInput(
            "bodyMarkdown must not contain disallowed control characters".to_owned(),
        ));
    }
    Ok(trimmed.to_owned())
}

fn validate_recipient_email(raw: &str) -> Result<String, AdminError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AdminError::InvalidInput(
            "recipient email must not be empty".to_owned(),
        ));
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(AdminError::InvalidInput(
            "recipient email must not contain whitespace or control characters".to_owned(),
        ));
    }
    let Some((local, domain)) = trimmed.split_once('@') else {
        return Err(AdminError::InvalidInput(
            "recipient email must contain `@`".to_owned(),
        ));
    };
    let domain_valid = domain.contains('.')
        && domain
            .split('.')
            .all(|label| !label.is_empty() && !label.starts_with('-') && !label.ends_with('-'));
    if local.is_empty() || domain.is_empty() || domain.contains('@') || !domain_valid {
        return Err(AdminError::InvalidInput(
            "recipient email is invalid".to_owned(),
        ));
    }
    Ok(trimmed.to_owned())
}

// ---------------------------------------------------------------------------
// Postgres service, runtime resolver, and HTTP handlers
// ---------------------------------------------------------------------------

#[cfg(feature = "postgres")]
mod postgres_impl {
    use std::collections::BTreeMap;

    use kit_core::extensions::AuditRegistry;
    use kit_core::i18n::IsoDateTime;
    use kit_core::inertia::render_page;
    use kit_core::tenancy::ActorContext;
    use laravel::db;
    use laravel::http::{IntoResponse, Json, Redirect, Request, Response, StatusCode};
    use laravel::mail::Message;
    use laravel::routing::Router;
    use serde_json::{Value, json};
    use uuid::Uuid;

    use crate::audit::{
        admin_audit_event, dispatch_secondary_hooks, emit_admin_audit, insert_audit_event_tx,
    };
    use crate::authz::require_platform_admin;
    use crate::db::with_platform_admin_tx;
    use crate::error::AdminError;
    use crate::provider::{DEFAULT_ROUTE_PREFIX, normalize_prefix};

    use super::{
        AUDIT_ACTION_MAIL_TEMPLATE_TEST_SENT, AUDIT_ACTION_MAIL_TEMPLATE_UPDATED,
        AdminMailPageProps, EmailTemplateDto, EmailTemplatePreviewDto, PERM_MAIL_MANAGE,
        PERM_MAIL_READ, PreviewEmailTemplateInput, RenderedEmail, SUPPORTED_LOCALES,
        SUPPORTED_TEMPLATE_KEYS, SendTestEmailInput, SendTestEmailResultDto,
        UpsertEmailTemplateInput, allowed_variables_for, builtin_default, builtin_defaults,
        find_unknown_variables, render_template, sample_variables_for, validate_body_markdown,
        validate_key_and_locale, validate_recipient_email, validate_subject,
    };

    #[derive(Debug, db::FromRow)]
    struct EmailTemplateRow {
        id: Uuid,
        template_key: String,
        locale: String,
        subject: String,
        body_markdown: String,
        enabled: bool,
        updated_by: Option<Uuid>,
        updated_at: jiff::Timestamp,
    }

    #[derive(Debug, db::FromRow)]
    struct RuntimeTemplateRow {
        subject: String,
        body_markdown: String,
    }

    impl From<EmailTemplateRow> for EmailTemplateDto {
        fn from(row: EmailTemplateRow) -> Self {
            let allowed_variables = allowed_variables_for(&row.template_key)
                .map(|vars| vars.iter().map(|v| (*v).to_owned()).collect())
                .unwrap_or_default();
            Self {
                id: Some(row.id),
                template_key: row.template_key,
                locale: row.locale,
                subject: row.subject,
                body_markdown: row.body_markdown,
                enabled: row.enabled,
                is_custom: true,
                allowed_variables,
                updated_by: row.updated_by,
                updated_at: Some(IsoDateTime::from_timestamp(row.updated_at)),
            }
        }
    }

    /// Service for managing and test-sending platform email templates.
    #[derive(Debug, Clone, Default)]
    pub struct MailTemplateService {
        audit: Option<AuditRegistry>,
    }

    impl MailTemplateService {
        /// Create a service backed by an optional [`AuditRegistry`].
        #[must_use]
        pub fn new(audit: Option<AuditRegistry>) -> Self {
            Self { audit }
        }

        /// List all 10 templates in deterministic order, merging persisted
        /// overrides over the built-in defaults.
        ///
        /// # Errors
        ///
        /// Returns [`AdminError::Unauthenticated`], [`AdminError::Forbidden`],
        /// or [`AdminError::Database`].
        pub async fn list_templates(
            &self,
            actor: &ActorContext,
        ) -> Result<AdminMailPageProps, AdminError> {
            require_platform_admin(actor, PERM_MAIL_READ)?;

            let rows = with_platform_admin_tx(actor, async |tx| {
                db::query!(
                    tx,
                    "SELECT id, template_key, locale, subject, body_markdown, enabled,
                            updated_by, updated_at
                    FROM kit_email_templates
                    ORDER BY template_key ASC, locale ASC"
                )
                .select_as::<EmailTemplateRow>()
                .await
                .map_err(|error| AdminError::from_db_error(&error))
            })
            .await?;

            let mut overrides: BTreeMap<(String, String), EmailTemplateDto> = BTreeMap::new();
            for row in rows {
                let dto = EmailTemplateDto::from(row);
                overrides.insert((dto.template_key.clone(), dto.locale.clone()), dto);
            }

            let mut templates = Vec::with_capacity(builtin_defaults().len());
            for key in SUPPORTED_TEMPLATE_KEYS {
                for locale in SUPPORTED_LOCALES {
                    if let Some(custom) = overrides.remove(&(key.to_owned(), locale.to_owned())) {
                        templates.push(custom);
                    } else if let Some(default) = builtin_default(key, locale) {
                        templates.push(EmailTemplateDto {
                            id: None,
                            template_key: default.template_key.to_owned(),
                            locale: default.locale.to_owned(),
                            subject: default.subject.to_owned(),
                            body_markdown: default.body_markdown.to_owned(),
                            enabled: true,
                            is_custom: false,
                            allowed_variables: default
                                .allowed_variables
                                .iter()
                                .map(|v| (*v).to_owned())
                                .collect(),
                            updated_by: None,
                            updated_at: None,
                        });
                    }
                }
            }

            Ok(AdminMailPageProps {
                templates,
                supported_keys: SUPPORTED_TEMPLATE_KEYS
                    .iter()
                    .map(|k| (*k).to_owned())
                    .collect(),
                supported_locales: SUPPORTED_LOCALES.iter().map(|l| (*l).to_owned()).collect(),
            })
        }

        /// Render a safe preview for the given template input.
        ///
        /// # Errors
        ///
        /// Returns [`AdminError::Unauthenticated`], [`AdminError::Forbidden`],
        /// or [`AdminError::InvalidInput`].
        pub fn preview_template(
            &self,
            actor: &ActorContext,
            input: &PreviewEmailTemplateInput,
        ) -> Result<EmailTemplatePreviewDto, AdminError> {
            require_platform_admin(actor, PERM_MAIL_READ)?;
            let (key, locale) = validate_key_and_locale(&input.template_key, &input.locale)?;
            let default = builtin_default(key, locale).ok_or_else(|| {
                AdminError::InvalidInput(format!("unsupported template `{key}` / `{locale}`"))
            })?;

            let subject = input.subject.as_deref().unwrap_or(default.subject);
            let body_markdown = input
                .body_markdown
                .as_deref()
                .unwrap_or(default.body_markdown);
            let default_vars;
            let variables = match &input.variables {
                Some(provided) => provided,
                None => {
                    default_vars = sample_variables_for(key, locale);
                    &default_vars
                }
            };

            let rendered = render_template(key, subject, body_markdown, variables)?;
            Ok(EmailTemplatePreviewDto {
                template_key: key.to_owned(),
                locale: locale.to_owned(),
                subject: rendered.subject,
                html: rendered.html,
                text: rendered.text,
                allowed_variables: default
                    .allowed_variables
                    .iter()
                    .map(|v| (*v).to_owned())
                    .collect(),
                unknown_variables: rendered.unknown_variables,
            })
        }

        /// Insert or update a template override and record an audit event
        /// atomically inside the same platform-admin transaction.
        ///
        /// # Errors
        ///
        /// Returns [`AdminError::Unauthenticated`], [`AdminError::Forbidden`],
        /// [`AdminError::InvalidInput`], [`AdminError::Audit`], or
        /// [`AdminError::Database`].
        pub async fn upsert_template(
            &self,
            actor: &ActorContext,
            input: &UpsertEmailTemplateInput,
        ) -> Result<EmailTemplateDto, AdminError> {
            let actor_id = require_platform_admin(actor, PERM_MAIL_MANAGE)?;
            let (key, locale) = validate_key_and_locale(&input.template_key, &input.locale)?;
            let subject = validate_subject(&input.subject)?;
            let body_owned = validate_body_markdown(&input.body_markdown)?;
            let unknown = find_unknown_variables(key, &subject, &body_owned)?;
            if !unknown.is_empty() {
                return Err(AdminError::InvalidInput(format!(
                    "unknown template variables: {}",
                    unknown.join(", ")
                )));
            }

            let enabled = input.enabled.unwrap_or(true);
            let new_id = Uuid::now_v7();
            let updated_by = actor_id.as_uuid();
            let key_owned = key.to_owned();
            let locale_owned = locale.to_owned();
            let target_id = format!("{key}:{locale}");

            let (row, event) = with_platform_admin_tx(actor, async |tx| {
                let row = db::query!(
                    tx,
                    "INSERT INTO kit_email_templates (
                        id, template_key, locale, subject, body_markdown, enabled,
                        updated_by, created_at, updated_at
                    )
                    VALUES (
                        {new_id}, {key_owned}, {locale_owned}, {subject}, {body_owned},
                        {enabled}, {updated_by}, now(), now()
                    )
                    ON CONFLICT (template_key, locale) DO UPDATE SET
                        subject = EXCLUDED.subject,
                        body_markdown = EXCLUDED.body_markdown,
                        enabled = EXCLUDED.enabled,
                        updated_by = EXCLUDED.updated_by,
                        updated_at = now()
                    RETURNING id, template_key, locale, subject, body_markdown, enabled,
                              updated_by, updated_at"
                )
                .select_one_as::<EmailTemplateRow>()
                .await
                .map_err(|error| AdminError::from_db_error(&error))?
                .ok_or_else(|| {
                    AdminError::Database("email template upsert returned no row".to_owned())
                })?;

                let event = admin_audit_event(
                    actor_id,
                    None,
                    AUDIT_ACTION_MAIL_TEMPLATE_UPDATED,
                    "email_template",
                    Some(&target_id),
                    json!({
                        "template_key": key,
                        "locale": locale,
                        "enabled": enabled,
                        "template_id": row.id,
                    }),
                );
                insert_audit_event_tx(tx, &event).await?;
                Ok((row, event))
            })
            .await?;

            dispatch_secondary_hooks(self.audit.as_ref(), &event).await;
            Ok(EmailTemplateDto::from(row))
        }

        /// Render and send a test email via `laravel::mail`, then emit an audit
        /// event.
        ///
        /// # Errors
        ///
        /// Returns [`AdminError::Unauthenticated`], [`AdminError::Forbidden`],
        /// [`AdminError::InvalidInput`], [`AdminError::Audit`], or
        /// [`AdminError::Database`].
        pub async fn send_test_template(
            &self,
            actor: &ActorContext,
            input: &SendTestEmailInput,
        ) -> Result<SendTestEmailResultDto, AdminError> {
            let actor_id = require_platform_admin(actor, PERM_MAIL_MANAGE)?;
            let to = validate_recipient_email(&input.to)?;
            let (key, locale) = validate_key_and_locale(&input.template_key, &input.locale)?;
            let default = builtin_default(key, locale).ok_or_else(|| {
                AdminError::InvalidInput(format!("unsupported template `{key}` / `{locale}`"))
            })?;

            let stored = if input.subject.is_none() || input.body_markdown.is_none() {
                with_platform_admin_tx(actor, async |tx| {
                    let key_owned = key.to_owned();
                    let locale_owned = locale.to_owned();
                    db::query!(
                        tx,
                        "SELECT subject, body_markdown
                        FROM kit_email_templates
                        WHERE template_key = {key_owned} AND locale = {locale_owned}
                        LIMIT 1"
                    )
                    .select_one_as::<RuntimeTemplateRow>()
                    .await
                    .map_err(|error| AdminError::from_db_error(&error))
                })
                .await?
            } else {
                None
            };

            let subject = input
                .subject
                .as_deref()
                .or_else(|| stored.as_ref().map(|row| row.subject.as_str()))
                .unwrap_or(default.subject);
            let body_markdown = match input.body_markdown.as_deref() {
                Some(custom) => {
                    let _ = validate_body_markdown(custom)?;
                    custom
                }
                None => stored
                    .as_ref()
                    .map(|row| row.body_markdown.as_str())
                    .unwrap_or(default.body_markdown),
            };

            let unknown = find_unknown_variables(key, subject, body_markdown)?;
            if !unknown.is_empty() {
                return Err(AdminError::InvalidInput(format!(
                    "unknown template variables: {}",
                    unknown.join(", ")
                )));
            }

            let default_vars;
            let variables = match &input.variables {
                Some(provided) => provided,
                None => {
                    default_vars = sample_variables_for(key, locale);
                    &default_vars
                }
            };

            let rendered = render_template(key, subject, body_markdown, variables)?;
            let message = Message::new()
                .subject(rendered.subject.as_str())
                .text(rendered.text.as_str())
                .html(rendered.html.as_str());

            let target_id = format!("{key}:{locale}");
            emit_admin_audit(
                self.audit.as_ref(),
                actor_id,
                None,
                AUDIT_ACTION_MAIL_TEMPLATE_TEST_SENT,
                "email_template",
                Some(&target_id),
                json!({
                    "template_key": key,
                    "locale": locale,
                    "to": to,
                }),
            )
            .await?;

            let sent = laravel::mail::to(to.as_str())
                .send(message)
                .await
                .map_err(|error| AdminError::Database(format!("mail delivery failed: {error}")))?;
            let message_id = sent.id().map(ToOwned::to_owned);

            Ok(SendTestEmailResultDto {
                to,
                template_key: key.to_owned(),
                locale: locale.to_owned(),
                subject: rendered.subject,
                message_id,
            })
        }
    }

    /// Resolve a template at runtime as normal `app_user` (relying on the RLS
    /// `enabled = TRUE` policy), falling back to the built-in default when no
    /// enabled override exists.
    ///
    /// # Errors
    ///
    /// Returns [`AdminError::InvalidInput`] for an unsupported key/locale or
    /// [`AdminError::Database`] if the database lookup fails.
    pub async fn resolve_runtime_template(
        template_key: &str,
        locale: &str,
        variables: &BTreeMap<String, String>,
    ) -> Result<RenderedEmail, AdminError> {
        let (key, canonical_locale) = validate_key_and_locale(template_key, locale)?;
        let default = builtin_default(key, canonical_locale).ok_or_else(|| {
            AdminError::InvalidInput(format!("unsupported template `{key}` / `{canonical_locale}`"))
        })?;

        let connection = db::default_connection().map_err(|error| AdminError::from_db_error(&error))?;
        let key_owned = key.to_owned();
        let locale_owned = canonical_locale.to_owned();
        let row = db::query!(
            connection,
            "SELECT subject, body_markdown
            FROM kit_email_templates
            WHERE template_key = {key_owned}
              AND locale = {locale_owned}
              AND enabled = TRUE
            LIMIT 1"
        )
        .select_one_as::<RuntimeTemplateRow>()
        .await
        .map_err(|error| AdminError::from_db_error(&error))?;

        let (subject, body_markdown) = match row {
            Some(ref found) => (found.subject.as_str(), found.body_markdown.as_str()),
            None => (default.subject, default.body_markdown),
        };
        render_template(key, subject, body_markdown, variables)
    }

    // -----------------------------------------------------------------------
    // HTTP handlers ready for P7-4 mounting
    // -----------------------------------------------------------------------

    /// Register the `/admin/mail*` routes on `route` under `prefix`.
    pub fn register_mail_template_routes(route: &mut Router, prefix: &str) {
        let base = normalize_prefix(prefix);
        route.get(&format!("{base}/mail"), list_templates);
        route.post(&format!("{base}/mail/preview"), preview_template);
        let upsert_base = base.clone();
        route.put(
            &format!("{base}/mail/templates"),
            move |request: Request| upsert_template_with_prefix(request, upsert_base.clone()),
        );
        route.post(&format!("{base}/mail/test"), send_test_template);
    }

    /// `GET {prefix}/mail` — renders the `Admin/Mail` Inertia page.
    pub async fn list_templates(request: Request) -> Response {
        let actor = match require_admin(&request, PERM_MAIL_READ) {
            Ok(actor) => actor,
            Err(response) => return response,
        };
        let service = resolve_service().await;
        match service.list_templates(&actor).await {
            Ok(props) => render_page(props).into_response(),
            Err(error) => admin_error_response(&error),
        }
    }

    /// `POST {prefix}/mail/preview` — returns a safe rendered template preview.
    pub async fn preview_template(request: Request) -> Response {
        let actor = match require_admin(&request, PERM_MAIL_READ) {
            Ok(actor) => actor,
            Err(response) => return response,
        };
        let input = match parse_body::<PreviewEmailTemplateInput>(&request) {
            Ok(input) => input,
            Err(response) => return response,
        };
        let service = resolve_service().await;
        match service.preview_template(&actor, &input) {
            Ok(preview) => Json(preview).into_response(),
            Err(error) => admin_error_response(&error),
        }
    }

    /// `PUT /admin/mail/templates` — upserts a template override using
    /// [`DEFAULT_ROUTE_PREFIX`] for Inertia redirects.
    pub async fn upsert_template(request: Request) -> Response {
        upsert_template_with_prefix(request, DEFAULT_ROUTE_PREFIX.to_owned()).await
    }

    /// `PUT {prefix}/mail/templates` — upserts a template override.
    pub async fn upsert_template_with_prefix(request: Request, prefix: String) -> Response {
        let actor = match require_admin(&request, PERM_MAIL_MANAGE) {
            Ok(actor) => actor,
            Err(response) => return response,
        };
        let input = match parse_body::<UpsertEmailTemplateInput>(&request) {
            Ok(input) => input,
            Err(response) => return response,
        };
        let base = normalize_prefix(&prefix);
        let service = resolve_service().await;
        match service.upsert_template(&actor, &input).await {
            Ok(template) => mutation_response(
                &request,
                &base,
                "/mail",
                json!({ "ok": true, "template": template }),
            ),
            Err(error) => admin_error_response(&error),
        }
    }

    /// `POST {prefix}/mail/test` — sends a test email via `laravel::mail`.
    pub async fn send_test_template(request: Request) -> Response {
        let actor = match require_admin(&request, PERM_MAIL_MANAGE) {
            Ok(actor) => actor,
            Err(response) => return response,
        };
        let input = match parse_body::<SendTestEmailInput>(&request) {
            Ok(input) => input,
            Err(response) => return response,
        };
        let service = resolve_service().await;
        match service.send_test_template(&actor, &input).await {
            Ok(result) => Json(json!({ "ok": true, "result": result })).into_response(),
            Err(error) => admin_error_response(&error),
        }
    }

    async fn resolve_service() -> MailTemplateService {
        let audit = laravel::resolve::<AuditRegistry>()
            .await
            .ok()
            .map(|injected| (*injected).clone());
        MailTemplateService::new(audit)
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

    fn require_admin(request: &Request, permission: &str) -> Result<ActorContext, Response> {
        let actor = require_actor(request)?;
        require_platform_admin(&actor, permission)
            .map_err(|error| admin_error_response(&error))?;
        Ok(actor)
    }

    fn parse_body<T: serde::de::DeserializeOwned>(request: &Request) -> Result<T, Response> {
        let Some(bytes) = request.content() else {
            return Err(error_json(
                StatusCode::BAD_REQUEST,
                "a JSON object body is required",
            ));
        };
        let text = std::str::from_utf8(bytes)
            .map_err(|_| error_json(StatusCode::BAD_REQUEST, "body must be valid UTF-8"))?;
        if text.trim().is_empty() {
            return Err(error_json(
                StatusCode::BAD_REQUEST,
                "a JSON object body is required",
            ));
        }
        let value: Value = serde_json::from_str(text)
            .map_err(|_| error_json(StatusCode::BAD_REQUEST, "body must be valid JSON"))?;
        match value {
            Value::Object(map) => serde_json::from_value(Value::Object(map)).map_err(|error| {
                error_json(StatusCode::BAD_REQUEST, format!("invalid payload: {error}"))
            }),
            _ => Err(error_json(
                StatusCode::BAD_REQUEST,
                "body must be a JSON object",
            )),
        }
    }

    fn is_inertia_request(request: &Request) -> bool {
        request
            .header("x-inertia")
            .is_some_and(|value| value.eq_ignore_ascii_case("true"))
    }

    fn mutation_response(request: &Request, base: &str, path: &str, body: Value) -> Response {
        if is_inertia_request(request) {
            Redirect::to(format!("{base}{path}"))
                .status(StatusCode::SEE_OTHER)
                .into_response()
        } else {
            Json(body).into_response()
        }
    }

    fn admin_error_response(error: &AdminError) -> Response {
        error_json(error.status_code(), error.public_message())
    }

    fn error_json(status: StatusCode, message: impl Into<String>) -> Response {
        (status, Json(json!({ "error": message.into() }))).into_response()
    }
}

#[cfg(feature = "postgres")]
pub use postgres_impl::{
    MailTemplateService, list_templates, preview_template, register_mail_template_routes,
    resolve_runtime_template, send_test_template, upsert_template, upsert_template_with_prefix,
};

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::TempDir;
    use ts_rs::Config;

    use super::*;

    #[test]
    fn xss_scripts_and_event_handlers_are_escaped_in_template_and_variables() {
        let mut vars = BTreeMap::new();
        vars.insert(
            "user_name".to_owned(),
            "<img src=x onerror=\"alert('xss')\">".to_owned(),
        );
        vars.insert("app_name".to_owned(), "<script>alert(1)</script>".to_owned());

        let rendered = render_template(
            "welcome",
            "Hi {{user_name}} from {{app_name}}",
            "<script>boom()</script>\n\nHello {{user_name}}!",
            &vars,
        )
        .expect("render");

        assert!(!rendered.html.contains("<script>"), "{}", rendered.html);
        assert!(!rendered.html.contains("<img"), "{}", rendered.html);
        assert!(
            rendered
                .html
                .contains("&lt;script&gt;boom()&lt;/script&gt;"),
            "{}",
            rendered.html
        );
        assert!(
            rendered
                .html
                .contains("&lt;img src=x onerror=&quot;alert(&#x27;xss&#x27;)&quot;&gt;"),
            "{}",
            rendered.html
        );
        assert!(rendered.text.contains("Hello <img src=x onerror=\"alert('xss')\">!"));
    }

    #[test]
    fn markdown_injection_via_variable_values_stays_literal_escaped_text() {
        let mut vars = BTreeMap::new();
        vars.insert(
            "user_name".to_owned(),
            "**bold** *italic* [click](https://evil.test)\n# Heading".to_owned(),
        );
        vars.insert("app_name".to_owned(), "`code`".to_owned());

        let rendered = render_template(
            "welcome",
            "Welcome to {{app_name}}",
            "Hello {{user_name}} from {{app_name}}.",
            &vars,
        )
        .expect("render");

        assert!(!rendered.html.contains("<strong>"), "{}", rendered.html);
        assert!(!rendered.html.contains("<em>"), "{}", rendered.html);
        assert!(!rendered.html.contains("<a "), "{}", rendered.html);
        assert!(!rendered.html.contains("<code>"), "{}", rendered.html);
        assert!(!rendered.html.contains("<h1>"), "{}", rendered.html);
        assert!(
            rendered.html.contains("[click](https://evil.test)"),
            "{}",
            rendered.html
        );
    }

    #[test]
    fn dangerous_url_schemes_are_neutralized_and_safe_schemes_are_allowed() {
        for bad in [
            "javascript:alert(1)",
            "JaVaScRiPt:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "vbscript:msgbox(1)",
            "  https://app.example.test/ok",
            "https://app.example.test/\r\nX-Injected: 1",
            "https://app.example.test/a b",
            "https://",
            "mailto:",
            "",
        ] {
            if bad == "  https://app.example.test/ok" {
                // `sanitize_url` trims per contract; leading whitespace is
                // rejected at link rendering time.
                assert_eq!(
                    sanitize_url(bad),
                    Some("https://app.example.test/ok".to_owned())
                );
            } else {
                assert_eq!(sanitize_url(bad), None, "expected reject for {bad:?}");
            }

            let mut vars = BTreeMap::new();
            vars.insert("action_url".to_owned(), bad.to_owned());
            let rendered = render_template(
                "welcome",
                "Subject",
                "Literal [Bad](javascript:alert(1)) and var [Var]({{action_url}})",
                &vars,
            )
            .expect("render");
            assert!(!rendered.html.contains("<a "), "for {bad:?}: {}", rendered.html);
            assert!(!rendered.text.contains("javascript:"), "{}", rendered.text);
            assert!(rendered.text.contains("Literal Bad and var Var"), "{}", rendered.text);
        }

        for safe in [
            "https://app.example.test/path?a=1&b=2",
            "http://localhost:8000/callback",
            "mailto:support@example.test",
        ] {
            assert_eq!(sanitize_url(safe), Some(safe.to_owned()));
            let mut vars = BTreeMap::new();
            vars.insert("action_url".to_owned(), safe.to_owned());
            let rendered =
                render_template("welcome", "Subject", "[Open]({{action_url}})", &vars)
                    .expect("render");
            assert!(
                rendered.html.contains(&format!(
                    "<a href=\"{}\" rel=\"noopener noreferrer\">Open</a>",
                    escape_html(safe)
                )),
                "{}",
                rendered.html
            );
            assert_eq!(rendered.text, format!("Open ({safe})"));
        }
    }

    #[test]
    fn subject_strips_crlf_and_control_characters() {
        let mut vars = BTreeMap::new();
        vars.insert("app_name".to_owned(), "Kit\r\nBcc: eve@example.test\x00!".to_owned());
        let rendered = render_template("welcome", "Hello\r\n\t{{app_name}}\x07", "Body", &vars)
            .expect("render");
        assert!(!rendered.subject.chars().any(char::is_control));
        assert_eq!(rendered.subject, "HelloKitBcc: eve@example.test!");
    }

    #[test]
    fn unknown_variables_are_detected_sorted_and_deduplicated() {
        let unknown = find_unknown_variables(
            "welcome",
            "Hi {{zeta}} and {{app_name}} and {{alpha}}",
            "Body with {{zeta}}, {{expires_in}}, and {{user_name}}",
        )
        .expect("scan");
        assert_eq!(unknown, vec!["alpha", "expires_in", "zeta"]);

        let rendered = render_template(
            "welcome",
            "{{zeta}} {{app_name}}",
            "Hello {{beta}}",
            &BTreeMap::new(),
        )
        .expect("render");
        assert_eq!(rendered.unknown_variables, vec!["beta", "zeta"]);
    }

    #[test]
    fn builtin_defaults_cover_all_keys_and_locales_with_brazilian_portuguese() {
        assert_eq!(builtin_defaults().len(), 10);
        for key in SUPPORTED_TEMPLATE_KEYS {
            for locale in SUPPORTED_LOCALES {
                let tpl = builtin_default(key, locale).expect("default must exist");
                assert!(!tpl.subject.trim().is_empty());
                assert!(!tpl.body_markdown.trim().is_empty());
                let unknown = find_unknown_variables(key, tpl.subject, tpl.body_markdown)
                    .expect("valid key");
                assert!(
                    unknown.is_empty(),
                    "unknown vars in {key}/{locale}: {unknown:?}"
                );

                if locale == "pt-BR" {
                    let combined = format!("{} {}", tpl.subject, tpl.body_markdown).to_lowercase();
                    assert!(
                        combined.contains("você"),
                        "pt-BR template {key} should use você"
                    );
                    assert!(
                        !combined.split_whitespace().any(|w| w == "tu" || w == "tua" || w == "teu"),
                        "pt-BR template {key} must not use European Portuguese forms"
                    );
                }

                let vars = sample_variables_for(key, locale);
                let rendered = render_template(key, tpl.subject, tpl.body_markdown, &vars)
                    .expect("render default");
                assert!(!rendered.subject.is_empty());
                assert!(!rendered.html.is_empty());
                assert!(!rendered.text.is_empty());
                assert!(rendered.unknown_variables.is_empty());
            }
        }

        assert_eq!(normalize_locale("pt"), Some("pt-BR"));
        assert_eq!(normalize_locale("pt_BR"), Some("pt-BR"));
        assert_eq!(normalize_locale("pt-br"), Some("pt-BR"));
        assert_eq!(normalize_locale("EN"), Some("en"));
        assert_eq!(normalize_locale("fr"), None);
    }

    #[test]
    fn mail_template_ts_exports_are_deterministic_camel_case_and_bigint_free() {
        let first_dir = TempDir::new().expect("temp dir");
        let second_dir = TempDir::new().expect("temp dir");

        for dir in [first_dir.path(), second_dir.path()] {
            let config = Config::new().with_out_dir(dir);
            AdminMailPageProps::export(&config).expect("AdminMailPageProps");
            EmailTemplateDto::export(&config).expect("EmailTemplateDto");
            EmailTemplatePreviewDto::export(&config).expect("EmailTemplatePreviewDto");
            SendTestEmailResultDto::export(&config).expect("SendTestEmailResultDto");
        }

        for file in MAIL_TEMPLATE_TYPE_FILES {
            let a = fs::read_to_string(first_dir.path().join(file)).expect("read first");
            let b = fs::read_to_string(second_dir.path().join(file)).expect("read second");
            assert_eq!(a, b, "non-deterministic export for {file}");
            assert!(!a.contains("bigint"), "bigint found in {file}:\n{a}");
        }

        let dto = fs::read_to_string(first_dir.path().join("EmailTemplateDto.ts")).expect("dto");
        assert!(dto.contains("templateKey: string"), "{dto}");
        assert!(dto.contains("bodyMarkdown: string"), "{dto}");
        assert!(dto.contains("isCustom: boolean"), "{dto}");
        assert!(dto.contains("allowedVariables: Array<string>"), "{dto}");

        let page =
            fs::read_to_string(first_dir.path().join("AdminMailPageProps.ts")).expect("page");
        assert!(page.contains("supportedKeys: Array<string>"), "{page}");
        assert!(page.contains("supportedLocales: Array<string>"), "{page}");

        let result = fs::read_to_string(first_dir.path().join("SendTestEmailResultDto.ts"))
            .expect("result");
        assert!(result.contains("messageId: string | null"), "{result}");
    }

    #[test]
    fn validation_hardening_rejects_nul_oversized_unicode_separators_and_bad_domains() {
        assert!(validate_body_markdown("hello\0world").is_err());
        assert!(validate_body_markdown("hello\nworld\t!").is_ok());
        assert!(validate_body_markdown(&"a".repeat(MAX_BODY_MARKDOWN_LEN + 1)).is_err());

        assert!(validate_subject(&"s".repeat(MAX_SUBJECT_LEN + 1)).is_err());
        assert!(validate_subject("hi\u{2028}there").is_err());
        assert!(validate_subject("hi\u{2029}there").is_err());

        let vars = BTreeMap::from([("user_name".to_owned(), "Ada\u{2028}Lovelace\u{2029}!".to_owned())]);
        let rendered = render_template("welcome", "Hi {{user_name}}", "Body", &vars).expect("render");
        assert!(!rendered.subject.contains('\u{2028}'));
        assert!(!rendered.subject.contains('\u{2029}'));
        assert_eq!(rendered.subject, "Hi AdaLovelace!");

        for bad in ["a@b", "a@-x.test", "a@x-.test", "a@.test", "a@test."] {
            assert!(validate_recipient_email(bad).is_err(), "{bad:?} must be rejected");
        }
        assert!(validate_recipient_email("ada@example.test").is_ok());
    }

    #[test]
    fn cta_button_renders_table_button_and_neutralizes_unsafe_urls() {
        for safe in [
            "https://app.example.test/verify?a=1&b=2",
            "http://localhost:8000/callback",
            "mailto:support@example.test",
        ] {
            let mut vars = BTreeMap::new();
            vars.insert("action_url".to_owned(), safe.to_owned());
            vars.insert("app_name".to_owned(), "Kit <App>".to_owned());

            let rendered = render_template(
                "welcome",
                "Subject",
                "[button:Open {{app_name}}]({{action_url}})",
                &vars,
            )
            .expect("render safe cta");

            assert!(
                rendered.html.contains(
                    "<table role=\"presentation\" cellspacing=\"0\" cellpadding=\"0\" border=\"0\" style=\"margin:22px 0;\"><tr><td style=\"border-radius:8px;background:#18181b;\">"
                ),
                "{}",
                rendered.html
            );
            assert!(
                rendered.html.contains(&format!(
                    "<a href=\"{}\" rel=\"noopener noreferrer\" style=\"display:inline-block;padding:12px 22px;color:#ffffff;font-size:14px;font-weight:600;text-decoration:none;border-radius:8px;\">Open Kit &lt;App&gt;</a>",
                    escape_html(safe)
                )),
                "{}",
                rendered.html
            );
            assert_eq!(rendered.text, format!("Open Kit <App> ({safe})"));
        }

        for bad in [
            "javascript:alert(1)",
            "JaVaScRiPt:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "vbscript:msgbox(1)",
            "  https://app.example.test/ok",
            "https://app.example.test/ok  ",
            "https://app.example.test/\r\nX-Injected: 1",
            "https://app.example.test/a b",
            "https://",
            "mailto:",
            "",
        ] {
            let mut vars = BTreeMap::new();
            vars.insert("action_url".to_owned(), bad.to_owned());
            vars.insert("user_name".to_owned(), "**Bob** <img src=x onerror=1>".to_owned());

            let rendered = render_template(
                "welcome",
                "Subject",
                "[button:Click {{user_name}}]({{action_url}})",
                &vars,
            )
            .expect("render unsafe cta");

            assert!(!rendered.html.contains("<a "), "for {bad:?}: {}", rendered.html);
            assert!(!rendered.html.contains("<strong>"), "{}", rendered.html);
            assert!(!rendered.html.contains("<img"), "{}", rendered.html);
            assert!(
                rendered
                    .html
                    .contains("<p>Click **Bob** &lt;img src=x onerror=1&gt;</p>"),
                "for {bad:?}: {}",
                rendered.html
            );
            assert_eq!(rendered.text, "Click **Bob** <img src=x onerror=1>");
        }
    }

    #[test]
    fn divider_and_blockquote_render_safely_with_inline_markdown_and_plain_text() {
        let mut vars = BTreeMap::new();
        vars.insert(
            "user_name".to_owned(),
            "<script>alert(1)</script>\n---\n> fake\n[button:Evil](https://evil.test)".to_owned(),
        );
        vars.insert("expires_in".to_owned(), "30 minutes".to_owned());

        let body = "Intro\n---\n***\n> Line **one** for {{user_name}}\n>\n> Expires in {{expires_in}}.";
        let rendered = render_template("verify_email", "Subject", body, &vars).expect("render");

        assert_eq!(
            rendered
                .html
                .matches("<hr style=\"border:0;border-top:1px solid #e4e4e7;margin:24px 0;\">")
                .count(),
            2,
            "{}",
            rendered.html
        );
        assert!(
            rendered.html.contains(
                "<blockquote style=\"margin:18px 0;padding:12px 16px;border-left:3px solid #18181b;background:#f4f4f5;border-radius:0 6px 6px 0;color:#3f3f46;\">Line <strong>one</strong> for &lt;script&gt;alert(1)&lt;/script&gt;\n---\n&gt; fake\n[button:Evil](https://evil.test)<br><br>Expires in 30 minutes.</blockquote>"
            ),
            "{}",
            rendered.html
        );
        assert!(!rendered.html.contains("<a "), "{}", rendered.html);
        assert!(!rendered.html.contains("<script>"), "{}", rendered.html);
        assert!(rendered.text.contains("Intro\n\n---\n\n---\n\n> Line one for "));
        assert!(rendered.text.contains("\n>\n> Expires in 30 minutes."));
    }

    #[test]
    fn transactional_html_wrapper_structure_and_chrome_escaping() {
        let mut vars = BTreeMap::new();
        vars.insert("app_name".to_owned(), "<script>alert('brand')</script>".to_owned());
        vars.insert(
            "support_email".to_owned(),
            "<img src=x onerror=\"alert(1)\"> support@example.test".to_owned(),
        );

        let rendered = render_template("welcome", "Subject", "Plain body", &vars).expect("render");
        for needle in [
            "<!DOCTYPE html>",
            "<html>",
            "<head>",
            "<meta charset=\"utf-8\">",
            "<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">",
            "<style>",
            "<body>",
            "max-width:560px",
            "&lt;script&gt;alert(&#x27;brand&#x27;)&lt;/script&gt;",
            "&lt;img src=x onerror=&quot;alert(1)&quot;&gt; support@example.test",
            "<p>Plain body</p>",
        ] {
            let haystack = if needle == "<body>" {
                "<body style="
            } else {
                needle
            };
            assert!(rendered.html.contains(haystack), "missing {haystack:?} in:\n{}", rendered.html);
        }
        for forbidden in ["<h1>", "<strong>", "<em>", "<code>", "<a ", "<script>", "<img"] {
            assert!(
                !rendered.html.contains(forbidden),
                "unexpected {forbidden:?} in wrapper:\n{}",
                rendered.html
            );
        }

        let empty_vars = BTreeMap::from([
            ("app_name".to_owned(), "   ".to_owned()),
            ("support_email".to_owned(), String::new()),
        ]);
        let minimal = render_template("welcome", "Subject", "Plain body", &empty_vars)
            .expect("render minimal");
        assert!(!minimal.html.contains("border-bottom:1px solid #f4f4f5;"));
        assert!(!minimal.html.contains("border-top:1px solid #f4f4f5;"));
    }

    #[test]
    fn builtin_defaults_render_responsive_shell_with_cta_callout_and_divider() {
        for key in SUPPORTED_TEMPLATE_KEYS {
            for locale in SUPPORTED_LOCALES {
                let tpl = builtin_default(key, locale).expect("default");
                let vars = sample_variables_for(key, locale);
                let rendered = render_template(key, tpl.subject, tpl.body_markdown, &vars)
                    .expect("render default");
                assert!(rendered.unknown_variables.is_empty(), "{key}/{locale}");
                assert!(rendered.html.contains("<!DOCTYPE html>"), "{key}/{locale}");
                assert!(rendered.html.contains("border-radius:8px;background:#18181b;"), "{key}/{locale}");
                assert!(rendered.html.contains("<blockquote "), "{key}/{locale}");
                assert!(rendered.html.contains("<hr "), "{key}/{locale}");
                assert!(rendered.html.contains("Kit App"), "{key}/{locale}");
                assert!(rendered.html.contains("support@example.test"), "{key}/{locale}");
            }
        }
    }
}

// ---------------------------------------------------------------------------
// PostgreSQL 17 integration tests (ignored unless PostgreSQL is available)
// ---------------------------------------------------------------------------

#[cfg(all(test, feature = "postgres"))]
mod pg_tests {
    use std::collections::BTreeMap;

    use kit_core::tenancy::{AccountId, AccountKind, AccountRole, ActorContext, UserId};
    use laravel::Application;
    use laravel::config::Env;
    use laravel::config::database::ConnectionConfig;
    use laravel::db;
    use laravel::mail::Message;
    use laravel::testing::MakesConsoleRequests;
    use uuid::Uuid;

    use crate::provider::AdminServiceProvider;

    use super::{
        AUDIT_ACTION_MAIL_TEMPLATE_TEST_SENT, AUDIT_ACTION_MAIL_TEMPLATE_UPDATED,
        MailTemplateService, PERM_MAIL_MANAGE, PERM_MAIL_READ, PreviewEmailTemplateInput,
        SendTestEmailInput, UpsertEmailTemplateInput, resolve_runtime_template,
    };

    const TEST_DB: &str = "kit_admin_mail_templates_test";
    static PG_TEST_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    fn pg_port() -> String {
        std::env::var("KIT_PG_PORT")
            .ok()
            .map(|p| p.trim().to_owned())
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| "55456".to_owned())
    }

    fn url(user: &str, password: &str, db_name: &str) -> String {
        format!(
            "postgres://{user}:{password}@127.0.0.1:{}/{db_name}",
            pg_port()
        )
    }

    fn test_app() -> Application {
        let app_url = url("app_user", "app_pass", TEST_DB);
        let admin_url = url("migrator_admin", "migrator_pass", TEST_DB);
        let super_url = url("postgres", "postgres", TEST_DB);
        let bootstrap_url = url("postgres", "postgres", "postgres");

        Application::configure()
            .replace_env(Env::default())
            .with_config(move |config, _| {
                config.cache.default = "memory".into();
                config.queue.default = "sync".into();
                config.database.default = "app".into();
                config
                    .database
                    .add_connection("app", ConnectionConfig::new(app_url).max_connections(4));
                config
                    .database
                    .add_connection("admin", ConnectionConfig::new(admin_url));
                config
                    .database
                    .add_connection("super", ConnectionConfig::new(super_url));
                config
                    .database
                    .add_connection("bootstrap", ConnectionConfig::new(bootstrap_url));
            })
            .with_providers(|providers| {
                providers.add(AdminServiceProvider::new());
            })
            .create()
    }

    async fn setup_db(app: &Application) {
        app.scope(async || {
            let bootstrap = db::connection("bootstrap").expect("bootstrap");
            for (role, attrs) in [
                (
                    "migrator_admin",
                    "LOGIN PASSWORD 'migrator_pass' NOSUPERUSER BYPASSRLS",
                ),
                (
                    "app_user",
                    "LOGIN PASSWORD 'app_pass' NOSUPERUSER NOBYPASSRLS NOINHERIT",
                ),
            ] {
                let exists = bootstrap
                    .query("SELECT count(*) FROM pg_roles WHERE rolname = $1")
                    .bind(role)
                    .scalar::<i64>()
                    .await
                    .expect("check role")
                    .unwrap_or(0);
                let stmt = if exists == 0 {
                    format!("CREATE ROLE {role} {attrs}")
                } else {
                    format!("ALTER ROLE {role} WITH {attrs}")
                };
                bootstrap
                    .query(db::AssertSqlSafe(stmt))
                    .statement()
                    .await
                    .expect("role ddl");
            }
            bootstrap
                .query("REVOKE migrator_admin FROM app_user")
                .statement()
                .await
                .expect("revoke");
            bootstrap
                .query(db::AssertSqlSafe(format!(
                    "DROP DATABASE IF EXISTS {TEST_DB} WITH (FORCE)"
                )))
                .statement()
                .await
                .expect("drop db");
            bootstrap
                .query(db::AssertSqlSafe(format!("CREATE DATABASE {TEST_DB}")))
                .statement()
                .await
                .expect("create db");

            let superuser = db::connection("super").expect("super");
            superuser
                .query("DROP SCHEMA IF EXISTS public CASCADE")
                .statement()
                .await
                .expect("drop schema");
            superuser
                .query("CREATE SCHEMA public AUTHORIZATION migrator_admin")
                .statement()
                .await
                .expect("create schema");
            superuser
                .query("GRANT USAGE ON SCHEMA public TO app_user")
                .statement()
                .await
                .expect("grant schema");
            superuser
                .query("REVOKE ALL ON SCHEMA public FROM PUBLIC")
                .statement()
                .await
                .expect("revoke schema");
        })
        .await;

        app.command("migrate --database admin --force")
            .await
            .assert_successful();
    }

    fn platform_admin(perms: &[&str]) -> ActorContext {
        ActorContext::authenticated(UserId::new(), "Admin", "admin@example.test")
            .with_platform_admin()
            .with_permissions(perms.iter().copied())
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL on KIT_PG_PORT"]
    async fn rls_enforces_admin_writes_and_enabled_only_runtime_reads() {
        let _guard = PG_TEST_LOCK.lock().await;
        let app = test_app();
        setup_db(&app).await;

        app.scope(async || {
            let admin_conn = db::connection("admin").expect("admin");
            let flags = admin_conn
                .query(
                    "SELECT relrowsecurity, relforcerowsecurity
                    FROM pg_class
                    WHERE relname = 'kit_email_templates'",
                )
                .select_one_as::<(bool, bool)>()
                .await
                .expect("pg_class")
                .expect("table exists");
            assert_eq!(flags, (true, true));

            let app_conn = db::default_connection().expect("app");
            let id = Uuid::now_v7();
            assert!(
                app_conn
                    .query(
                        "INSERT INTO kit_email_templates
                            (id, template_key, locale, subject, body_markdown, enabled)
                        VALUES ($1, 'welcome', 'en', 'Subj', 'Body', true)"
                    )
                    .bind(id)
                    .statement()
                    .await
                    .is_err(),
                "non-admin INSERT must fail under RLS"
            );

            // SET LOCAL app.is_platform_admin = 'true' allows full CRUD.
            db::transaction(async |tx| {
                tx.query("SELECT set_config('app.is_platform_admin', 'true', true)")
                    .scalar::<String>()
                    .await?;
                tx.query(
                    "INSERT INTO kit_email_templates
                        (id, template_key, locale, subject, body_markdown, enabled)
                    VALUES ($1, 'welcome', 'en', 'Custom Welcome', 'Hello {{user_name}}', true)"
                )
                .bind(id)
                .statement()
                .await?;
                tx.query(
                    "UPDATE kit_email_templates SET subject = 'Custom Welcome v2' WHERE id = $1"
                )
                .bind(id)
                .statement()
                .await?;
                let count = tx
                    .query("SELECT count(*) FROM kit_email_templates WHERE id = $1")
                    .bind(id)
                    .scalar::<i64>()
                    .await?
                    .unwrap_or(0);
                assert_eq!(count, 1);
                Ok(())
            })
            .await
            .expect("admin CRUD via app.is_platform_admin");

            let mut vars = BTreeMap::new();
            vars.insert("user_name".to_owned(), "Ada".to_owned());
            let resolved = resolve_runtime_template("welcome", "en", &vars)
                .await
                .expect("resolve enabled override");
            assert_eq!(resolved.subject, "Custom Welcome v2");

            let updated_enabled = app_conn
                .query("UPDATE kit_email_templates SET subject = 'Hijack' WHERE id = $1")
                .bind(id)
                .update()
                .await;
            assert!(
                matches!(updated_enabled, Err(_) | Ok(0)),
                "non-admin UPDATE on enabled row must not succeed: {updated_enabled:?}"
            );

            let deleted_enabled = app_conn
                .query("DELETE FROM kit_email_templates WHERE id = $1")
                .bind(id)
                .update()
                .await;
            assert!(
                matches!(deleted_enabled, Err(_) | Ok(0)),
                "non-admin DELETE on enabled row must not succeed: {deleted_enabled:?}"
            );

            // Disable the row as admin -> non-admin cannot see it and falls back.
            db::transaction(async |tx| {
                tx.query("SELECT set_config('app.is_platform_admin', 'true', true)")
                    .scalar::<String>()
                    .await?;
                tx.query("UPDATE kit_email_templates SET enabled = false WHERE id = $1")
                    .bind(id)
                    .statement()
                    .await?;
                Ok(())
            })
            .await
            .expect("disable row");

            let visible = app_conn
                .query("SELECT count(*) FROM kit_email_templates WHERE id = $1")
                .bind(id)
                .scalar::<i64>()
                .await
                .expect("select")
                .unwrap_or(-1);
            assert_eq!(visible, 0, "disabled row must be hidden from app_user");

            let fallback = resolve_runtime_template("welcome", "en", &vars)
                .await
                .expect("fallback default");
            assert!(fallback.subject.starts_with("Welcome to"), "{}", fallback.subject);

            let updated_disabled = app_conn
                .query("UPDATE kit_email_templates SET subject = 'Hijack' WHERE id = $1")
                .bind(id)
                .update()
                .await
                .expect("update disabled affected");
            assert_eq!(updated_disabled, 0, "non-admin UPDATE on disabled row must affect 0 rows");

            let deleted_disabled = app_conn
                .query("DELETE FROM kit_email_templates WHERE id = $1")
                .bind(id)
                .update()
                .await
                .expect("delete disabled affected");
            assert_eq!(deleted_disabled, 0, "non-admin DELETE on disabled row must affect 0 rows");

            // Admin DELETE succeeds.
            db::transaction(async |tx| {
                tx.query("SELECT set_config('app.is_platform_admin', 'true', true)")
                    .scalar::<String>()
                    .await?;
                let deleted = tx
                    .query("DELETE FROM kit_email_templates WHERE id = $1")
                    .bind(id)
                    .update()
                    .await?;
                assert_eq!(deleted, 1);
                Ok(())
            })
            .await
            .expect("admin delete");
        })
        .await;
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL on KIT_PG_PORT"]
    async fn service_authz_upsert_audit_preview_and_test_send() {
        let _guard = PG_TEST_LOCK.lock().await;
        let app = test_app();
        setup_db(&app).await;

        app.scope(async || {
            let fake = laravel::mail::fake();
            let service = MailTemplateService::new(None);

            // Authz checks.
            assert_eq!(
                service.list_templates(&ActorContext::anonymous()).await,
                Err(crate::error::AdminError::Unauthenticated)
            );
            let tenant_owner = ActorContext::authenticated(UserId::new(), "Owner", "o@example.test")
                .with_permissions(["*"])
                .with_active_account(AccountId::new(), AccountKind::Organization, AccountRole::Owner);
            assert!(matches!(
                service.list_templates(&tenant_owner).await,
                Err(crate::error::AdminError::Forbidden(_))
            ));

            let reader = platform_admin(&[PERM_MAIL_READ]);
            let manager = platform_admin(&[PERM_MAIL_READ, PERM_MAIL_MANAGE]);

            let listed = service.list_templates(&reader).await.expect("list");
            assert_eq!(listed.templates.len(), 10);
            assert!(listed.templates.iter().all(|t| !t.is_custom));

            let upsert_input = UpsertEmailTemplateInput {
                template_key: "welcome".to_owned(),
                locale: "pt-BR".to_owned(),
                subject: "Olá, {{user_name}}!".to_owned(),
                body_markdown: "Bem-vindo ao **{{app_name}}**.\n\n[Abrir]({{action_url}})".to_owned(),
                enabled: Some(true),
            };
            assert!(matches!(
                service.upsert_template(&reader, &upsert_input).await,
                Err(crate::error::AdminError::Forbidden(_))
            ));

            let saved = service.upsert_template(&manager, &upsert_input).await.expect("upsert");
            assert!(saved.is_custom);
            assert_eq!(saved.id.expect("id").get_version_num(), 7);

            let preview = service
                .preview_template(
                    &reader,
                    &PreviewEmailTemplateInput {
                        template_key: "welcome".to_owned(),
                        locale: "pt-BR".to_owned(),
                        subject: Some("Oi {{unknown_var}}".to_owned()),
                        body_markdown: None,
                        variables: None,
                    },
                )
                .expect("preview");
            assert_eq!(preview.unknown_variables, vec!["unknown_var"]);

            let result = service
                .send_test_template(
                    &manager,
                    &SendTestEmailInput {
                        to: "ada@example.test".to_owned(),
                        template_key: "welcome".to_owned(),
                        locale: "pt-BR".to_owned(),
                        subject: None,
                        body_markdown: None,
                        variables: None,
                    },
                )
                .await
                .expect("send test");
            assert_eq!(result.to, "ada@example.test");
            assert_eq!(fake.sent::<Message>().len(), 1);

            let admin_conn = db::connection("admin").expect("admin");
            let updated_count = admin_conn
                .query("SELECT count(*) FROM kit_audit_events WHERE action = $1")
                .bind(AUDIT_ACTION_MAIL_TEMPLATE_UPDATED)
                .scalar::<i64>()
                .await
                .expect("updated audit")
                .unwrap_or(0);
            let test_sent_count = admin_conn
                .query("SELECT count(*) FROM kit_audit_events WHERE action = $1")
                .bind(AUDIT_ACTION_MAIL_TEMPLATE_TEST_SENT)
                .scalar::<i64>()
                .await
                .expect("test sent audit")
                .unwrap_or(0);
            assert_eq!(updated_count, 1);
            assert_eq!(test_sent_count, 1);
        })
        .await;
    }
}
