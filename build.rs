fn main() -> std::io::Result<()> {
    const ICON_PATH: &str = "assets/icon/icon3.ico";

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={ICON_PATH}");
    println!("cargo:rerun-if-env-changed=CARGO_PKG_VERSION");

    if cfg!(target_os = "windows")
        && std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
    {
        winres::WindowsResource::new()
            .set_icon(ICON_PATH)
            .set("ProductName", "FrameDiff")
            .set("FileDescription", "Media Comparison Viewer")
            .compile()?;

        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
            // GNU linkers can skip winres's archive because the resource has no symbol references.
            let out_dir = std::env::var_os("OUT_DIR").expect("Cargo supplies OUT_DIR");
            let resource = std::path::PathBuf::from(out_dir).join("resource.o");
            println!("cargo:rustc-link-arg-bin=framediff={}", resource.display());
        }
    }

    Ok(())
}
