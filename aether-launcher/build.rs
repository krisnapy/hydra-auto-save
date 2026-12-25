fn main() {
    println!("cargo:rerun-if-env-changed=AETHER_SEED");
    let seed = std::env::var_os("AETHER_SEED")
        .map(|path| {
            println!("cargo:rerun-if-changed={}", path.to_string_lossy());
            std::fs::read(path).expect("missing manifest seed")
        })
        .unwrap_or_default();
    std::fs::write(
        std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("seed.gz"),
        seed,
    )
    .unwrap();
    tauri_build::build();
}
