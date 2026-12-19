//! Notes types: the Postgres-backed DTO and the props of the `Notes/Index` page.

use kit_core::InertiaPage;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A stored note, as the frontend receives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "NoteDto.ts")]
pub struct NoteDto {
    /// UUIDv7 identifier, as text.
    pub id: String,
    /// Note title.
    pub title: String,
    /// Note body.
    pub body: String,
    /// Creation time, as an ISO-8601 UTC string.
    pub created_at: String,
}

/// The props of the `Notes/Index` page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "NotesIndexProps.ts")]
pub struct NotesIndexProps {
    /// The stored notes, oldest first.
    pub notes: Vec<NoteDto>,
    /// Whether the actor may create a note.
    pub can_create: bool,
    /// The module's route prefix, so the page can post back without hardcoding it.
    pub route_prefix: String,
}

impl InertiaPage for NotesIndexProps {
    const COMPONENT: &'static str = "Notes/Index";
}

/// The JSON body of `POST /notes`.
#[laravel::input]
#[validate(anyone)]
pub struct CreateNote {
    /// Note title.
    #[validate(required, max_length(255))]
    pub title: String,
    /// Note body.
    #[validate(required)]
    pub body: String,
}
