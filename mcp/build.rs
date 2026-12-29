fn main() {
    // Tauri does this for the app; without it a PC needs a separate C++ runtime.
    static_vcruntime::metabuild();
}
