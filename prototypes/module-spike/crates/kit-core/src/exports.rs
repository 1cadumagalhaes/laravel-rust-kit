//! Deterministic Rust → TypeScript export of the kit shell's public types.

use std::error::Error;
use std::fs;
use std::io;
use std::path::Path;

use ts_rs::{Config, TS};

use crate::types::{AuthUserProps, NavItem, SharedProps};

/// Write `NavItem.ts`, `AuthUserProps.ts`, and `SharedProps.ts` into `out_dir`.
///
/// The output is byte-for-byte deterministic: `ts-rs` derives every declaration from the Rust
/// type, and the files never embed timestamps or absolute paths.
///
/// # Errors
///
/// Returns the I/O error when the directory or file can't be written, or the `ts-rs` export error
/// when a type has no export path.
pub fn export_core_types(out_dir: &Path) -> Result<(), Box<dyn Error>> {
    fs::create_dir_all(out_dir)?;
    let config = Config::new().with_out_dir(out_dir);

    write(out_dir, "NavItem.ts", NavItem::export_to_string(&config)?)?;
    write(
        out_dir,
        "AuthUserProps.ts",
        AuthUserProps::export_to_string(&config)?,
    )?;
    write(
        out_dir,
        "SharedProps.ts",
        SharedProps::export_to_string(&config)?,
    )?;

    Ok(())
}

fn write(out_dir: &Path, name: &str, contents: String) -> io::Result<()> {
    fs::write(out_dir.join(name), contents)
}
