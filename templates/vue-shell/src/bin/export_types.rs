//! Deterministically writes the Rust → TypeScript contract of the kit shell into
//! `resources/js/types/generated/`.
//!
//! Run it after changing an exported contract, and commit the result:
//!
//! ```shell
//! cargo run --bin export_types
//! ```

use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/js/types/generated");

    let written = app::modules::registered::export_module_types(&out_dir)?;

    println!("wrote {} files to {}", written.len(), out_dir.display());
    Ok(())
}
