fn main() {
    println!("cargo:rerun-if-changed=windows.manifest");
    let manifest = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap())
        .join("windows.manifest");
    println!("cargo:rustc-link-arg-bin=StatBar=/MANIFEST:EMBED");
    println!(
        "cargo:rustc-link-arg-bin=StatBar=/MANIFESTINPUT:{}",
        manifest.display()
    );
}
