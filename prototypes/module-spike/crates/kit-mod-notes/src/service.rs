//! Reads and writes notes in Postgres through `DatabaseManager`.

use laravel::db::Connection;
use uuid::Uuid;

use crate::types::NoteDto;

/// The notes store. Registered as a singleton by `NotesServiceProvider`.
#[derive(Debug, Default)]
pub struct NotesService;

impl NotesService {
    /// List every note, oldest first.
    ///
    /// # Errors
    ///
    /// Returns the database error when the connection or the query fails.
    pub async fn list(&self) -> laravel::Result<Vec<NoteDto>> {
        let rows = connection()?
            .query("SELECT id, title, body, created_at FROM notes ORDER BY created_at ASC, id ASC")
            .select()
            .await?;

        rows.into_iter()
            .map(|row| {
                let id: Uuid = row.try_get("id")?;
                Ok(NoteDto {
                    id: id.to_string(),
                    title: row.try_get("title")?,
                    body: row.try_get("body")?,
                    created_at: row.try_get("created_at")?,
                })
            })
            .collect()
    }

    /// Insert a note and return it.
    ///
    /// # Errors
    ///
    /// Returns the database error when the connection or the insert fails.
    pub async fn create(&self, title: String, body: String) -> laravel::Result<NoteDto> {
        let id = Uuid::now_v7();
        // ISO-8601 in UTC, at second precision: a fixed width, so text `ORDER BY created_at`
        // sorts chronologically and the string parses with any JavaScript `Date`.
        let created_at = laravel::now().strftime("%Y-%m-%dT%H:%M:%SZ").to_string();

        connection()?
            .query("INSERT INTO notes (id, title, body, created_at) VALUES ($1, $2, $3, $4)")
            .bind(id)
            .bind(title.clone())
            .bind(body.clone())
            .bind(created_at.clone())
            .insert()
            .await?;

        Ok(NoteDto {
            id: id.to_string(),
            title,
            body,
            created_at,
        })
    }
}

fn connection() -> laravel::Result<Connection> {
    let default = laravel::config().database.default.clone();
    laravel::db::manager().connection(&default)
}
