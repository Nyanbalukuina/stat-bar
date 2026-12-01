fn main() {
    println!("cargo:rustc-check-cfg=cfg(statbar_portable)");
    let licenses = "STATBAR_LICENSE_ARCHIVE";
    println!("cargo:rerun-if-env-changed={licenses}");
    if let Some(value) = std::env::var_os(licenses) {
        let path = std::fs::canonicalize(value).expect("distribution license archive is missing");
        println!("cargo:rerun-if-changed={}", path.display());
        println!("cargo:rustc-env={licenses}={}", path.display());
        println!("cargo:rustc-cfg=statbar_portable");
    }

    println!("cargo:rerun-if-changed=windows.manifest");
    let manifest = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap())
        .join("windows.manifest");
    println!("cargo:rustc-link-arg-bin=StatBar=/MANIFEST:EMBED");
    println!(
        "cargo:rustc-link-arg-bin=StatBar=/MANIFESTINPUT:{}",
        manifest.display()
    );
}
