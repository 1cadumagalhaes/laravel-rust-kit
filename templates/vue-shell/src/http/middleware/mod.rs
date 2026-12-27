//! The application's `web` middleware, appended after the framework defaults.

mod handle_inertia_requests;

// `#[middleware]` names the generated unit struct after the function, so the
// module that holds it needs a different name.
#[path = "localize.rs"]
mod localize_middleware;
#[path = "security_headers.rs"]
mod security_headers_middleware;
#[path = "tenant_span.rs"]
mod tenant_span_middleware;

pub use handle_inertia_requests::HandleInertiaRequests;
pub use localize_middleware::localize;
pub use security_headers_middleware::security_headers;
pub use tenant_span_middleware::tenant_span;
