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

    let policy = format!(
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
    );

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
