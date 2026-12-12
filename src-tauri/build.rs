#[allow(dead_code)]
#[path = "src/commentlint.rs"]
mod commentlint;

fn main() {
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=tests");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=../scripts");
    println!("cargo:rerun-if-changed=../src");
    println!("cargo:rerun-if-changed=../index.html");
    println!("cargo:rerun-if-changed=../vite.config.ts");
    let manifest = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("manifest"));
    if let Err(err) = commentlint::scan_product(&manifest) {
        eprintln!("{err}");
        std::process::exit(1);
    }
    #[cfg(feature = "window")]
    tauri_build::build();
}
