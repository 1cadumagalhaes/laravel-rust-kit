//! Public legal document handlers (`/terms`, `/privacy`).
//!
//! All entity names, domains, contact addresses, and update dates are
//! parameterized via `APP_NAME`, `APP_URL`, and `LEGAL_*` environment
//! variables with neutral fallbacks.

use kit_core::ActorContext;
use laravel::http::{IntoResponse, Json, Request, Response, StatusCode};
use laravel::inertia;
use serde::Serialize;

use crate::config::kit;

const DEFAULT_APP_URL: &str = "http://localhost";
const DEFAULT_CONTACT_EMAIL: &str = "privacy@example.com";
const DEFAULT_UPDATED_AT: &str = "2026-12-27";

/// Legal entity metadata rendered in Terms of Service and Privacy Policy pages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LegalMeta {
    /// Application display name (`APP_NAME`).
    pub app_name: String,
    /// Public application base URL (`APP_URL`).
    pub app_url: String,
    /// Operating legal entity name (`LEGAL_COMPANY_NAME`, defaults to `app_name`).
    pub company_name: String,
    /// Privacy / legal contact email (`LEGAL_CONTACT_EMAIL`).
    pub contact_email: String,
    /// Document last-updated date (`LEGAL_UPDATED_AT`).
    pub updated_at: String,
}

/// One titled section of a legal document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LegalSectionDto {
    /// Stable anchor identifier.
    pub id: String,
    /// Localized section heading.
    pub heading: String,
    /// Localized section body.
    pub body: String,
}

/// Inertia props for `Public/Terms` and `Public/Privacy`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LegalDocumentProps {
    /// Localized document title.
    pub title: String,
    /// Localized short summary line.
    pub subtitle: String,
    /// Last-updated date string.
    pub updated_at: String,
    /// Normalized locale (`"pt-BR"` or `"en"`).
    pub locale: String,
    /// Entity metadata referenced by the document.
    pub meta: LegalMeta,
    /// Ordered localized sections.
    pub sections: Vec<LegalSectionDto>,
}

impl LegalMeta {
    /// Resolve legal metadata using an arbitrary key lookup function.
    #[must_use]
    pub fn from_lookup<F>(lookup: F) -> Self
    where
        F: Fn(&str) -> Option<String>,
    {
        let app_name = clean_value(lookup("APP_NAME")).unwrap_or_else(|| kit::APP_NAME.to_owned());
        let app_url = normalize_legal_url(lookup("APP_URL"));
        let company_name =
            clean_value(lookup("LEGAL_COMPANY_NAME")).unwrap_or_else(|| app_name.clone());
        let contact_email = clean_value(lookup("LEGAL_CONTACT_EMAIL"))
            .unwrap_or_else(|| DEFAULT_CONTACT_EMAIL.to_owned());
        let updated_at = clean_value(lookup("LEGAL_UPDATED_AT"))
            .unwrap_or_else(|| DEFAULT_UPDATED_AT.to_owned());

        Self {
            app_name,
            app_url,
            company_name,
            contact_email,
            updated_at,
        }
    }

    fn from_runtime() -> Self {
        let config = laravel::config();
        let config_app_name = config.app.name.clone();
        let config_app_url = config.app.url.clone();

        Self::from_lookup(|key| match key {
            "APP_NAME" => std::env::var(key)
                .ok()
                .filter(|v| !v.trim().is_empty())
                .or_else(|| clean_value(Some(config_app_name.clone()))),
            "APP_URL" => std::env::var(key)
                .ok()
                .filter(|v| !v.trim().is_empty())
                .or_else(|| clean_value(Some(config_app_url.clone()))),
            _ => std::env::var(key).ok(),
        })
    }
}

/// Renders the `Public/Terms` Inertia page.
///
/// # Errors
///
/// Returns a Laravel error only if response serialization fails.
pub async fn terms(request: Request) -> laravel::Result<Response> {
    let meta = LegalMeta::from_runtime();
    let locale = resolve_locale(&request);
    let props = build_terms_props(&meta, &locale);
    Ok(inertia::render("Public/Terms", props).into_response())
}

/// Renders the `Public/Privacy` Inertia page.
///
/// # Errors
///
/// Returns a Laravel error only if response serialization fails.
pub async fn privacy(request: Request) -> laravel::Result<Response> {
    let meta = LegalMeta::from_runtime();
    let locale = resolve_locale(&request);
    let props = build_privacy_props(&meta, &locale);
    Ok(inertia::render("Public/Privacy", props).into_response())
}

/// Returns public, consent-gated telemetry configuration as JSON (`GET /telemetry/config.json`).
pub async fn telemetry_config(request: Request) -> Response {
    let consent = crate::config::telemetry::has_telemetry_consent_cookie(request.header("cookie"));
    let dto = crate::config::telemetry::TelemetryConfig::from_env().to_public_dto(consent);
    Json(dto)
        .into_response()
        .with_status(StatusCode::OK)
        .with_header("cache-control", "no-store")
        .with_header("vary", "cookie")
}

/// Build localized Terms of Service props.
#[must_use]
pub fn build_terms_props(meta: &LegalMeta, locale: &str) -> LegalDocumentProps {
    let normalized = normalize_locale(locale);
    if normalized == "pt-BR" {
        return LegalDocumentProps {
            title: "Termos de Uso".to_owned(),
            subtitle: format!(
                "Condições de acesso e utilização do serviço {}, operado por {}.",
                meta.app_name, meta.company_name
            ),
            updated_at: meta.updated_at.clone(),
            locale: normalized.to_owned(),
            meta: meta.clone(),
            sections: vec![
                section(
                    "acceptance",
                    "1. Aceitação dos termos",
                    format!(
                        "Ao acessar ou utilizar {} ({}), você concorda com estes Termos de Uso e com a Política de Privacidade operada por {}.",
                        meta.app_name, meta.app_url, meta.company_name
                    ),
                ),
                section(
                    "account",
                    "2. Conta e segurança",
                    "Você é responsável por manter a confidencialidade das suas credenciais, fornecer informações verdadeiras e notificar imediatamente qualquer acesso não autorizado à sua conta.",
                ),
                section(
                    "acceptable-use",
                    "3. Uso aceitável",
                    "É proibido utilizar o serviço para atividades ilícitas, distribuição de malware, tentativa de contornar controles de segurança, abuso de limites técnicos ou violação de direitos de terceiros.",
                ),
                section(
                    "billing",
                    "4. Cobrança e cancelamento",
                    "Recursos pagos são cobrados conforme o plano selecionado no momento da contratação. Você pode cancelar assinaturas futuras pelas configurações da conta; eventuais reembolsos seguem a legislação aplicável e as condições exibidas no checkout.",
                ),
                section(
                    "availability",
                    "5. Disponibilidade e limitação de responsabilidade",
                    format!(
                        "{} envida esforços razoáveis para manter {} disponível, mas o serviço é fornecido no estado em que se encontra, podendo passar por manutenções programadas ou interrupções externas. Na extensão permitida por lei, a responsabilidade total limita-se ao valor efetivamente pago nos últimos 12 meses.",
                        meta.company_name, meta.app_name
                    ),
                ),
                section(
                    "contact",
                    "6. Contato",
                    format!(
                        "Dúvidas sobre estes termos podem ser enviadas para {}.",
                        meta.contact_email
                    ),
                ),
            ],
        };
    }

    LegalDocumentProps {
        title: "Terms of Service".to_owned(),
        subtitle: format!(
            "Conditions governing access to and use of {}, operated by {}.",
            meta.app_name, meta.company_name
        ),
        updated_at: meta.updated_at.clone(),
        locale: normalized.to_owned(),
        meta: meta.clone(),
        sections: vec![
            section(
                "acceptance",
                "1. Acceptance of terms",
                format!(
                    "By accessing or using {} ({}), you agree to these Terms of Service and the accompanying Privacy Policy operated by {}.",
                    meta.app_name, meta.app_url, meta.company_name
                ),
            ),
            section(
                "account",
                "2. Accounts and security",
                "You are responsible for safeguarding your credentials, providing accurate account information, and promptly notifying us of any unauthorized access to your account.",
            ),
            section(
                "acceptable-use",
                "3. Acceptable use",
                "You may not use the service for unlawful purposes, distributing malware, attempting to bypass security controls, abusing rate or resource limits, or infringing third-party rights.",
            ),
            section(
                "billing",
                "4. Billing and cancellation",
                "Paid features are billed according to the plan selected at checkout. You may cancel future renewals from your account settings; refunds follow applicable law and the terms presented at purchase.",
            ),
            section(
                "availability",
                "5. Availability and liability",
                format!(
                    "{} makes reasonable efforts to keep {} available, but the service is provided as-is and may undergo maintenance or external outages. To the extent permitted by law, aggregate liability is limited to amounts paid in the preceding 12 months.",
                    meta.company_name, meta.app_name
                ),
            ),
            section(
                "contact",
                "6. Contact",
                format!(
                    "Questions regarding these terms may be sent to {}.",
                    meta.contact_email
                ),
            ),
        ],
    }
}

/// Build localized Privacy Policy / LGPD props.
#[must_use]
pub fn build_privacy_props(meta: &LegalMeta, locale: &str) -> LegalDocumentProps {
    let normalized = normalize_locale(locale);
    if normalized == "pt-BR" {
        return LegalDocumentProps {
            title: "Política de Privacidade (LGPD)".to_owned(),
            subtitle: format!(
                "Como {} coleta, utiliza, protege e permite o controle de dados pessoais em {}.",
                meta.company_name, meta.app_name
            ),
            updated_at: meta.updated_at.clone(),
            locale: normalized.to_owned(),
            meta: meta.clone(),
            sections: vec![
                section(
                    "controller",
                    "1. Controlador e encarregado",
                    format!(
                        "O controlador dos dados tratados em {} ({}) é {}. Para solicitações de privacidade ou contato com o encarregado (DPO), escreva para {}.",
                        meta.app_name, meta.app_url, meta.company_name, meta.contact_email
                    ),
                ),
                section(
                    "data-collected",
                    "2. Dados coletados",
                    "Podemos tratar dados cadastrais (nome, e-mail, preferências de idioma e fuso horário), registros de autenticação e segurança, informações de faturamento processadas por parceiros de pagamento e mensagens enviadas voluntariamente pelo formulário de contato (armazenando apenas o hash SHA-256 com salt do IP).",
                ),
                section(
                    "legal-basis",
                    "3. Finalidade e bases legais",
                    "Os dados são tratados para execução do contrato, cumprimento de obrigações legais e regulatórias, prevenção à fraude e segurança da informação (legítimo interesse) e, quando aplicável, mediante consentimento explícito para telemetria opcional e comunicações.",
                ),
                section(
                    "sharing",
                    "4. Compartilhamento e operadores",
                    "Compartilhamos apenas o estritamente necessário com operadores de infraestrutura, e-mail transacional e pagamento, sob obrigações contratuais de confidencialidade e segurança compatíveis com a LGPD.",
                ),
                section(
                    "retention-rights",
                    "5. Retenção e direitos do titular",
                    format!(
                        "Mantemos os dados pelo período necessário às finalidades informadas ou exigido por lei. Você pode solicitar confirmação, acesso, correção, anonimização, portabilidade ou eliminação de dados (DSAR) pelas configurações de privacidade ou pelo e-mail {}.",
                        meta.contact_email
                    ),
                ),
                section(
                    "cookies-telemetry",
                    "6. Cookies e telemetria opcional",
                    "Cookies essenciais garantem sessão autenticada e proteção CSRF. Telemetria de erros e analytics de produto permanecem desativados por padrão e só são carregados após consentimento explícito do visitante.",
                ),
                section(
                    "updates",
                    "7. Atualizações desta política",
                    format!(
                        "Esta política pode ser atualizada para refletir melhorias de segurança ou exigências legais. A data da revisão vigente é {}.",
                        meta.updated_at
                    ),
                ),
            ],
        };
    }

    LegalDocumentProps {
        title: "Privacy Policy".to_owned(),
        subtitle: format!(
            "How {} collects, uses, safeguards, and honors privacy rights across {}.",
            meta.company_name, meta.app_name
        ),
        updated_at: meta.updated_at.clone(),
        locale: normalized.to_owned(),
        meta: meta.clone(),
        sections: vec![
            section(
                "controller",
                "1. Controller and contact",
                format!(
                    "The data controller for {} ({}) is {}. Privacy inquiries and data protection officer requests may be sent to {}.",
                    meta.app_name, meta.app_url, meta.company_name, meta.contact_email
                ),
            ),
            section(
                "data-collected",
                "2. Data we collect",
                "We may process account details (name, email, locale, and timezone preferences), authentication and security logs, billing metadata handled by payment processors, and contact form submissions (storing only a salted SHA-256 hash of the client IP).",
            ),
            section(
                "legal-basis",
                "3. Legal basis and purpose",
                "Personal data is processed to perform our contract with you, comply with legal obligations, protect security and prevent abuse, and—where required—rely on explicit consent for optional telemetry and analytics.",
            ),
            section(
                "sharing",
                "4. Sharing and processors",
                "We share personal data only as necessary with vetted infrastructure, transactional email, and payment processors bound by confidentiality and security obligations.",
            ),
            section(
                "retention-rights",
                "5. Retention and your rights",
                format!(
                    "Data is retained only as long as needed for the stated purposes or legal requirements. You may request confirmation, access, correction, anonymization, portability, or deletion (DSAR) via account privacy settings or by contacting {}.",
                    meta.contact_email
                ),
            ),
            section(
                "cookies-telemetry",
                "6. Cookies and optional telemetry",
                "Strictly necessary cookies support session state and CSRF protection. Error monitoring and product analytics are disabled by default and load only after explicit visitor consent.",
            ),
            section(
                "updates",
                "7. Policy updates",
                format!(
                    "We may update this policy to reflect security improvements or legal requirements. The current effective revision date is {}.",
                    meta.updated_at
                ),
            ),
        ],
    }
}

fn section(id: &str, heading: &str, body: impl Into<String>) -> LegalSectionDto {
    LegalSectionDto {
        id: id.to_owned(),
        heading: heading.to_owned(),
        body: body.into(),
    }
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

fn normalize_locale(locale: &str) -> &'static str {
    let trimmed = locale.trim().to_ascii_lowercase();
    if trimmed == "pt" || trimmed.starts_with("pt-") || trimmed.starts_with("pt_") {
        "pt-BR"
    } else {
        "en"
    }
}

fn clean_value(raw: Option<String>) -> Option<String> {
    raw.and_then(|value| {
        let trimmed = value.trim();
        if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
            None
        } else {
            Some(trimmed.to_owned())
        }
    })
}

fn normalize_legal_url(raw: Option<String>) -> String {
    let Some(trimmed) = clean_value(raw) else {
        return DEFAULT_APP_URL.to_owned();
    };
    let trimmed = trimmed.trim_end_matches('/');
    let Some(rest) = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
    else {
        return DEFAULT_APP_URL.to_owned();
    };
    if rest.is_empty()
        || rest.chars().any(char::is_whitespace)
        || rest.contains('@')
        || rest.contains('?')
        || rest.contains('#')
    {
        return DEFAULT_APP_URL.to_owned();
    }
    let host = rest.split('/').next().unwrap_or_default();
    if host.is_empty() || host.starts_with(':') {
        return DEFAULT_APP_URL.to_owned();
    }
    trimmed.to_owned()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn lookup_from(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: BTreeMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        move |key| map.get(key).cloned()
    }

    #[test]
    fn legal_meta_uses_neutral_fallbacks_and_overrides() {
        let defaults = LegalMeta::from_lookup(lookup_from(&[]));
        assert_eq!(defaults.app_name, kit::APP_NAME);
        assert_eq!(defaults.app_url, "http://localhost");
        assert_eq!(defaults.company_name, kit::APP_NAME);
        assert_eq!(defaults.contact_email, "privacy@example.com");
        assert_eq!(defaults.updated_at, "2026-12-27");

        let custom = LegalMeta::from_lookup(lookup_from(&[
            ("APP_NAME", "Example Product"),
            ("APP_URL", "https://example.test///"),
            ("LEGAL_COMPANY_NAME", "Example Holdings Ltd"),
            ("LEGAL_CONTACT_EMAIL", "dpo@example.test"),
            ("LEGAL_UPDATED_AT", "2027-01-15"),
        ]));
        assert_eq!(custom.app_name, "Example Product");
        assert_eq!(custom.app_url, "https://example.test");
        assert_eq!(custom.company_name, "Example Holdings Ltd");
        assert_eq!(custom.contact_email, "dpo@example.test");
        assert_eq!(custom.updated_at, "2027-01-15");

        for unsafe_url in [
            "javascript:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "//evil.example",
            "https://user:pass@example.test",
            "https://example.test?foo=bar",
            "https://example.test#frag",
        ] {
            let safe = LegalMeta::from_lookup(lookup_from(&[("APP_URL", unsafe_url)]));
            assert_eq!(
                safe.app_url, "http://localhost",
                "unsafe APP_URL should fall back: {unsafe_url:?}"
            );
        }
    }

    #[test]
    fn builds_localized_terms_and_privacy_documents() {
        let meta = LegalMeta::from_lookup(lookup_from(&[
            ("APP_NAME", "Sample App"),
            ("APP_URL", "https://sample.example"),
            ("LEGAL_COMPANY_NAME", "Sample Corp"),
            ("LEGAL_CONTACT_EMAIL", "legal@sample.example"),
            ("LEGAL_UPDATED_AT", "2026-12-27"),
        ]));

        let terms_en = build_terms_props(&meta, "en-US");
        assert_eq!(terms_en.locale, "en");
        assert_eq!(terms_en.title, "Terms of Service");
        assert_eq!(terms_en.sections.len(), 6);
        assert!(terms_en.sections[0].body.contains("Sample Corp"));
        assert!(terms_en.sections[5].body.contains("legal@sample.example"));

        let terms_pt = build_terms_props(&meta, "pt_br");
        assert_eq!(terms_pt.locale, "pt-BR");
        assert_eq!(terms_pt.title, "Termos de Uso");
        assert_eq!(terms_pt.sections.len(), 6);

        let privacy_pt = build_privacy_props(&meta, "pt-BR");
        assert_eq!(privacy_pt.locale, "pt-BR");
        assert!(privacy_pt.title.contains("LGPD"));
        assert_eq!(privacy_pt.sections.len(), 7);
        assert!(privacy_pt.sections[4].body.contains("DSAR"));

        let privacy_en = build_privacy_props(&meta, "fr");
        assert_eq!(privacy_en.locale, "en");
        assert_eq!(privacy_en.title, "Privacy Policy");
        assert_eq!(privacy_en.sections.len(), 7);
        assert!(privacy_en.sections[0].body.contains("legal@sample.example"));
    }
}
