// Frontend WASM binary entry point.
// This `main` function is the entry point for Trunk to compile this crate into
// a WASM binary and produce the `dist/` artifacts for embedding by the backend.
fn main() {
    frontend::mount_app();
}
