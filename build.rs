fn main() {
    // Embed the app icon into clipx.exe.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/clipx.ico");
        res.set("ProductName", "clipx");
        res.set("FileDescription", "clipx clipboard manager");
        if let Err(e) = res.compile() {
            println!("cargo:warning=icon not embedded: {e}");
        }
    }
}
