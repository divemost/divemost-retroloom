fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=packaging/retroloom.ico");
        winresource::WindowsResource::new()
            .set_icon("packaging/retroloom.ico")
            .set("ProductName", "Retroloom")
            .set("FileDescription", "Retroloom ROM library manager")
            .set("ProductVersion", env!("CARGO_PKG_VERSION"))
            .compile()
            .expect("Embed Windows icon and version");
    }
}
