use laravel::inertia::{self, Page, props};

/// The public landing page.
pub async fn show() -> Page {
    inertia::render(
        "Welcome",
        props! {
            canLogin => true,
            canRegister => true,
        },
    )
}

/// The signed-in dashboard.
///
/// The page itself reads the shell props that
/// `http::middleware::HandleInertiaRequests` shares on every response.
pub async fn dashboard() -> Page {
    inertia::render("Dashboard", ())
}
