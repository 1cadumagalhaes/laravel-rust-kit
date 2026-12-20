use laravel::http::{Next, Response, middleware};
use laravel::prelude::*;
use tracing::Instrument;

/// Annotate every `web` request with the tenant it is scoped to.
///
/// The span runs inside the `web` group, after the session and the tenant
/// context are established, so the account identifier is the one the request was
/// authorized for. The value is only a log/span attribute: authorization reads
/// the tenant from the container, never from a header or from this span.
#[middleware]
pub async fn tenant_span(request: Request, next: Next) -> Response {
    let tenant_id = kit_core::current_account_id().unwrap_or_else(|| "anonymous".to_owned());
    let path = request.path().to_owned();

    let span = tracing::info_span!("http.tenant", tenant.id = %tenant_id, http.path = %path);

    next.run(request).instrument(span).await
}
