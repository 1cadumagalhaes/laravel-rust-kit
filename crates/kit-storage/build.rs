fn main() {
    // Cargo cannot watch a directory on its own: adding or removing a migration must rebuild the
    // crate so `laravel::db::migrations!` embeds the new file.
    println!("cargo:rerun-if-changed=database/migrations");
}
