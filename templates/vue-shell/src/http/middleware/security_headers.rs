use laravel::http::{Next, Response, middleware};
use laravel::prelude::*;

/// Content Security Policy for the rendered shell.
///
/// `style-src` allows inline styles because Inertia and Tailwind's runtime
/// helpers set a few `style` attributes; `script-src` allows no inline script
/// outside debug. Vite's dev server and its HMR socket are allowed only while
/// `APP_DEBUG` is on, which production never sets.
///
/// In debug mode a per-request CSP nonce is generated and registered with
/// `laravel::view::use_csp_nonce`, so the inline script tags that `vite` and
/// `vite_react_refresh` render for Vite dev, React Fast Refresh and the
/// framework's reload client carry `nonce="..."` and pass the policy.
/// Production allows `'self'` only: no nonce, no `'unsafe-inline'`.
#[middleware]
pub async fn security_headers(request: Request, next: Next) -> Response {
    let is_debug = laravel::config().app.debug;
    let script_src = if is_debug {
        // `use_csp_nonce` must run before the view renders, so `vite` and
        // `vite_react_refresh` can stamp the nonce on their inline scripts.
        let nonce = laravel::str::random(32);
        laravel::view::use_csp_nonce(&nonce);
        format!("'self' 'nonce-{nonce}' http://127.0.0.1:5174")
    } else {
        "'self'".to_owned()
    };
    let style_src = if is_debug {
        "'self' 'unsafe-inline' https://fonts.bunny.net http://127.0.0.1:5174"
    } else {
        "'self' 'unsafe-inline' https://fonts.bunny.net"
    };
    let connect_src = if is_debug {
        "'self' http://127.0.0.1:5174 ws://127.0.0.1:5174"
    } else {
        "'self'"
    };

    let telemetry_csp = crate::config::telemetry::TelemetryConfig::from_env().csp_sources();
    let script_src = append_csp_sources(script_src, &telemetry_csp.script_origins);
    let connect_src = append_csp_sources(connect_src, &telemetry_csp.connect_origins);
    let policy = build_csp_policy(&script_src, style_src, &connect_src);

    // `X-Frame-Options` and `X-Content-Type-Options` come from the framework's
    // global `SecurityHeaders`; these are added alongside them, never instead.
    next.run(request)
        .await
        .with_header("content-security-policy", policy)
        .with_header("referrer-policy", "strict-origin-when-cross-origin")
        .with_header(
            "permissions-policy",
            "camera=(), microphone=(), geolocation=()",
        )
}

fn append_csp_sources(base: impl Into<String>, origins: &[String]) -> String {
    let mut directive = base.into();
    for origin in origins {
        if !origin.is_empty() {
            directive.push(' ');
            directive.push_str(origin);
        }
    }
    directive
}

fn build_csp_policy(script_src: &str, style_src: &str, connect_src: &str) -> String {
    format!(
        "default-src 'self'; \
         script-src {script_src}; \
         style-src {style_src}; \
         img-src 'self' data: https:; \
         font-src 'self' data: https://fonts.bunny.net; \
         connect-src {connect_src}; \
         frame-ancestors 'self'; \
         base-uri 'self'; \
         form-action 'self'; \
         object-src 'none'"
    )
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use crate::config::telemetry::TelemetryConfig;

    use super::*;

    fn prod_policy_for(pairs: &[(&str, &str)]) -> String {
        let map: BTreeMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        let telemetry_csp = TelemetryConfig::from_lookup(|key| map.get(key).cloned()).csp_sources();
        let script_src = append_csp_sources("'self'", &telemetry_csp.script_origins);
        let style_src = "'self' 'unsafe-inline' https://fonts.bunny.net";
        let connect_src = append_csp_sources("'self'", &telemetry_csp.connect_origins);
        build_csp_policy(&script_src, style_src, &connect_src)
    }

    #[test]
    fn unconfigured_production_policy_stays_pure_self() {
        let policy = prod_policy_for(&[]);
        assert!(policy.contains("script-src 'self';"));
        assert!(policy.contains("connect-src 'self';"));
        assert!(!policy.contains("nonce"));
        assert!(!policy.contains("unsafe-eval"));
    }

    #[test]
    fn ga4_policy_adds_script_and_connect_origins() {
        let policy = prod_policy_for(&[
            ("ANALYTICS_PROVIDER", "ga4"),
            ("ANALYTICS_SITE_ID", "G-ABC12345"),
        ]);
        assert!(policy.contains("script-src 'self' https://www.googletagmanager.com;"));
        assert!(policy.contains(
            "connect-src 'self' https://analytics.google.com https://region1.google-analytics.com https://www.google-analytics.com;"
        ));
    }

    #[test]
    fn posthog_and_sentry_policy_adds_exact_origins_without_userinfo() {
        let policy = prod_policy_for(&[
            ("ANALYTICS_PROVIDER", "posthog"),
            ("ANALYTICS_SITE_ID", "phc_test"),
            ("ANALYTICS_API_HOST", "https://eu.i.posthog.com"),
            ("SENTRY_DSN", "https://pubsecret@o99.ingest.sentry.io/42"),
        ]);
        assert!(policy.contains("script-src 'self' https://eu-assets.i.posthog.com;"));
        assert!(policy.contains(
            "connect-src 'self' https://eu-assets.i.posthog.com https://eu.i.posthog.com https://o99.ingest.sentry.io;"
        ));
        assert!(!policy.contains("pubsecret"));
    }
}
