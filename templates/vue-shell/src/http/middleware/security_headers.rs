use laravel::http::{Next, Response, middleware};
use laravel::prelude::*;

/// Content Security Policy for the rendered shell.
///
/// `style-src` allows inline styles because Inertia and Tailwind's runtime
/// helpers set a few `style` attributes; `script-src` does not, so an injected
/// script cannot run. Vite's dev server and its HMR socket are allowed only while
/// `APP_DEBUG` is on, which production never sets.
#[middleware]
pub async fn security_headers(request: Request, next: Next) -> Response {
    let is_debug = laravel::config().app.debug;
    let script_src = if is_debug {
        "'self' http://127.0.0.1:5174"
    } else {
        "'self'"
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
