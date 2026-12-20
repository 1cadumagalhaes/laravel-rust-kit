fn main() {
    // Migrations are included at compile time, so adding or editing one rebuilds the crate.
    println!("cargo::rerun-if-changed=database/migrations");
}
