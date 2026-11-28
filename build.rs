//! Windows: the VANADIUM NC icon inside vanadium-nc.exe (Explorer, Start menu,
//! desktop shortcut, task bar). Nothing to do on the other systems.
fn main() {
    println!("cargo:rerun-if-changed=packaging/windows/vanadium-nc.ico");
    #[cfg(windows)]
    {
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("packaging/windows/vanadium-nc.ico");
            res.set("ProductName", "VANADIUM NC");
            res.set("FileDescription", "VANADIUM NC");
            if let Err(e) = res.compile() {
                println!("cargo:warning=icon not embedded: {e}");
            }
        }
    }
}
