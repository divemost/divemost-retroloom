fn main() {
    developer_credentials();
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

/// Builds Retroloom's own ScreenScraper developer ID into release artifacts.
///
/// The values come from the `RETROLOOM_DEVID` and `RETROLOOM_DEVPASSWORD`
/// environment variables (GitHub secrets in the Windows workflow) and are never
/// in the repository. They are XOR-masked only so they don't show up as plain
/// text in the binary; anyone determined can recover them. Builds without the
/// variables ask the user for a developer ID, as before.
fn developer_credentials() {
    println!("cargo:rerun-if-env-changed=RETROLOOM_DEVID");
    println!("cargo:rerun-if-env-changed=RETROLOOM_DEVPASSWORD");
    let value = |name| {
        std::env::var(name)
            .ok()
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
    };
    let code = match (value("RETROLOOM_DEVID"), value("RETROLOOM_DEVPASSWORD")) {
        (Some(id), Some(password)) => {
            let seed = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0x9e37_79b9, |d| d.as_nanos() as u64)
                ^ u64::from(std::process::id());
            let mut state = seed | 1;
            let key: Vec<u8> = (0..32)
                .map(|_| {
                    state ^= state << 13;
                    state ^= state >> 7;
                    state ^= state << 17;
                    (state >> 24) as u8
                })
                .collect();
            let mask = |s: &str| {
                s.bytes()
                    .enumerate()
                    .map(|(i, b)| b ^ key[i % key.len()])
                    .collect::<Vec<u8>>()
            };
            println!("cargo:warning=Building in the ScreenScraper developer ID");
            format!(
                "pub const BUILT_IN: Option<(&[u8], &[u8], &[u8])> = Some((&{:?}, &{:?}, &{:?}));\n",
                key,
                mask(&id),
                mask(&password)
            )
        }
        _ => "pub const BUILT_IN: Option<(&[u8], &[u8], &[u8])> = None;\n".to_owned(),
    };
    let out = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("developer.rs");
    std::fs::write(out, code).expect("Write developer credentials module");
}
