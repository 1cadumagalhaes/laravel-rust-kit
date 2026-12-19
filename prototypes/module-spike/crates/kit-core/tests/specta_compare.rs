//! Compares `ts-rs` (the runtime contract exporter) with `specta` on the same shape.
//!
//! `specta` is a dev-dependency only. This test pins what the kit would gain or lose by
//! switching, and keeps both exporters honest: if `ts-rs` changes how it writes an optional
//! field, the comparison fails and the contract is reviewed.

use kit_core::NavItem;
use serde::Serialize;
use specta::Type;
use ts_rs::{Config, TS};

/// The same field set as [`NavItem`], declared for `specta`.
#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
struct SpectaNavItem {
    id: String,
    module_id: String,
    label: String,
    href: String,
    icon: String,
    required_permission: Option<String>,
    order: i32,
}

fn ts_rs_output() -> String {
    let config = Config::new().with_out_dir("target/contract-compare/ts-rs");
    NavItem::export_to_string(&config).expect("ts-rs exports NavItem")
}

fn specta_output() -> Result<String, String> {
    let types = specta::Types::default().register::<SpectaNavItem>();
    specta_typescript::Typescript::default()
        .export(&types, specta_serde::Format)
        .map_err(|error| error.to_string())
}

#[test]
fn nav_item_contract_shape_matches_between_ts_rs_and_specta() {
    let ts_rs = ts_rs_output();

    let specta = specta_output().expect("specta exports SpectaNavItem");

    println!("--- ts-rs ---\n{ts_rs}\n--- specta ---\n{specta}\n");

    for field in [
        "id",
        "moduleId",
        "label",
        "href",
        "icon",
        "requiredPermission",
        "order",
    ] {
        assert!(
            ts_rs.contains(field),
            "ts-rs output is missing `{field}`:\n{ts_rs}"
        );
        assert!(
            specta.contains(field),
            "specta output is missing `{field}`:\n{specta}"
        );
    }

    // The one structural difference that matters, and the reason the kit exports with `ts-rs`.
    //
    // `ts-rs` writes `requiredPermission` as a required field that is `null` when absent, which is
    // the shape of the JSON the server sends: `serde` serializes `Option::None` as `null`, not by
    // omitting the key. `specta` (with `specta-serde`'s `Format`) writes it as an optional field
    // (`requiredPermission?: string | null`), so its output would describe a payload the server
    // never produces and a frontend that must handle an absent key.
    assert!(
        ts_rs.contains("requiredPermission: string | null"),
        "ts-rs no longer renders `Option<String>` as `string | null`:\n{ts_rs}"
    );
    assert!(
        specta.contains("requiredPermission?: string | null"),
        "specta changed how it renders `Option<String>`; review the comparison:\n{specta}"
    );

    // Formatting difference: both emit a `type` alias, doc comments, and a trailing semicolon.
    // `ts-rs` also emits per-field doc comments carried from `NavItem` (`SpectaNavItem` omits them).
    assert!(
        ts_rs.contains("export type NavItem = {"),
        "ts-rs changed its declaration form:\n{ts_rs}"
    );
    assert!(
        specta.contains("export type SpectaNavItem = {"),
        "specta changed its declaration form:\n{specta}"
    );
}
