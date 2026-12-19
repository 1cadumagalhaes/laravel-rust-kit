//! Bookmarks types: the Postgres-backed DTO and the props of the `Bookmarks/Index` page.

use kit_core::InertiaPage;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A stored bookmark, as the frontend receives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "BookmarkDto.ts")]
pub struct BookmarkDto {
    /// UUIDv7 identifier, as text.
    pub id: String,
    /// Bookmark title.
    pub title: String,
    /// Bookmark URL.
    pub url: String,
    /// Optional free-form tag.
    pub tag: Option<String>,
    /// Creation time, as an ISO-8601 UTC string.
    pub created_at: String,
}

/// The props of the `Bookmarks/Index` page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "BookmarksIndexProps.ts")]
pub struct BookmarksIndexProps {
    /// The stored bookmarks, oldest first.
    pub bookmarks: Vec<BookmarkDto>,
    /// Whether the actor may create a bookmark.
    pub can_create: bool,
    /// The module's route prefix, so the page can post back without hardcoding it.
    pub route_prefix: String,
}

impl InertiaPage for BookmarksIndexProps {
    const COMPONENT: &'static str = "Bookmarks/Index";
}

/// The JSON body of `POST /bookmarks`.
#[laravel::input]
#[validate(anyone)]
pub struct CreateBookmark {
    /// Bookmark title.
    #[validate(required, max_length(255))]
    pub title: String,
    /// Bookmark URL.
    #[validate(required, max_length(2048), url("http", "https"))]
    pub url: String,
    /// Optional free-form tag.
    pub tag: Option<String>,
}
