//! Deterministic Rust → TypeScript export of the bookmarks module's public types.

use std::error::Error;
use std::fs;
use std::io;
use std::path::Path;

use ts_rs::{Config, TS};

use crate::types::{BookmarkDto, BookmarksIndexProps};

/// Write `BookmarkDto.ts` and `BookmarksIndexProps.ts` into `out_dir`.
///
/// # Errors
///
/// Returns the I/O error when the directory or file can't be written, or the `ts-rs` export error
/// when a type has no export path.
pub fn export_bookmarks_types(out_dir: &Path) -> Result<(), Box<dyn Error>> {
    fs::create_dir_all(out_dir)?;
    let config = Config::new().with_out_dir(out_dir);

    write(
        out_dir,
        "BookmarkDto.ts",
        BookmarkDto::export_to_string(&config)?,
    )?;
    write(
        out_dir,
        "BookmarksIndexProps.ts",
        BookmarksIndexProps::export_to_string(&config)?,
    )?;

    Ok(())
}

fn write(out_dir: &Path, name: &str, contents: String) -> io::Result<()> {
    fs::write(out_dir.join(name), contents)
}
