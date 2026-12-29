fn main() {
    // tauri-codegen wants frontendDist to exist even for a plain `cargo check`, and Vite empties
    // it on every build, so make sure the directory is there before codegen runs.
    let _ = std::fs::create_dir_all("../dist");
    // tauri-codegen copies frontendDist into OUT_DIR and never emits a rerun line for the source
    // directory, so a frontend-only change would otherwise ship a stale binary.
    println!("cargo:rerun-if-changed=../dist");
    tauri_build::build()
}
