//! Reads and writes bookmarks in Postgres through `DatabaseManager`.

use laravel::db::Connection;
use uuid::Uuid;

use crate::types::BookmarkDto;

/// The bookmarks store. Registered as a singleton by `BookmarksServiceProvider`.
#[derive(Debug, Default)]
pub struct BookmarksService;

impl BookmarksService {
    /// List every bookmark, oldest first.
    ///
    /// # Errors
    ///
    /// Returns the database error when the connection or the query fails.
    pub async fn list(&self) -> laravel::Result<Vec<BookmarkDto>> {
        let rows = connection()?
            .query(
                "SELECT id, title, url, tag, created_at FROM bookmarks \
                 ORDER BY created_at ASC, id ASC",
            )
            .select()
            .await?;

        rows.into_iter()
            .map(|row| {
                let id: Uuid = row.try_get("id")?;
                Ok(BookmarkDto {
                    id: id.to_string(),
                    title: row.try_get("title")?,
                    url: row.try_get("url")?,
                    tag: row.try_get("tag")?,
                    created_at: row.try_get("created_at")?,
                })
            })
            .collect()
    }

    /// Insert a bookmark and return it.
    ///
    /// # Errors
    ///
    /// Returns the database error when the connection or the insert fails.
    pub async fn create(
        &self,
        title: String,
        url: String,
        tag: Option<String>,
    ) -> laravel::Result<BookmarkDto> {
        let id = Uuid::now_v7();
        // ISO-8601 in UTC, at second precision: a fixed width, so text `ORDER BY created_at`
        // sorts chronologically and the string parses with any JavaScript `Date`.
        let created_at = laravel::now().strftime("%Y-%m-%dT%H:%M:%SZ").to_string();

        connection()?
            .query(
                "INSERT INTO bookmarks (id, title, url, tag, created_at) \
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(id)
            .bind(title.clone())
            .bind(url.clone())
            .bind(tag.clone())
            .bind(created_at.clone())
            .insert()
            .await?;

        Ok(BookmarkDto {
            id: id.to_string(),
            title,
            url,
            tag,
            created_at,
        })
    }
}

fn connection() -> laravel::Result<Connection> {
    let default = laravel::config().database.default.clone();
    laravel::db::manager().connection(&default)
}
