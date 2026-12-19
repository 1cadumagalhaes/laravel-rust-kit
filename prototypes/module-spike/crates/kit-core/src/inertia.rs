//! Page rendering helpers that tie a Rust props type to its Inertia component name.

use laravel::inertia::Page;
use serde::Serialize;

/// A Rust props type that renders one Inertia page.
///
/// Implementing this next to the props struct keeps the component name in one place, so a
/// module cannot render `Notes/Index` from a type that belongs to another page.
pub trait InertiaPage {
    /// The Inertia component this type renders, such as `Notes/Index`.
    const COMPONENT: &'static str;
}

/// Render the page of `P`.
///
/// `props` may be any `Serialize` type that serializes to a JSON object.
pub fn render_page<P: InertiaPage + Serialize>(props: P) -> Page {
    laravel::inertia::render(P::COMPONENT, props)
}
