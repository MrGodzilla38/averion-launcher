// Embeds the Averion icon into the Windows executable so Explorer, the taskbar
// shortcut and the Start menu show it. Other platforms need no build step; the
// Linux desktop entry lives under assets/linux/.
fn main() {
    println!("cargo:rerun-if-changed=assets/logo/averion.ico");
    println!("cargo:rerun-if-changed=build.rs");
    embed_windows_icon();
    stage_env_config();
}

// The launcher embeds its configuration so the executable starts without a
// sidecar `.env` file. `.env` is gitignored, so a fresh clone (and any build
// without one) stages `.env.example` instead; both are watched so adding or
// editing `.env` relinks the next build with the new values.
fn stage_env_config() {
    println!("cargo:rerun-if-changed=.env");
    println!("cargo:rerun-if-changed=.env.example");
    let source = if std::path::Path::new(".env").is_file() {
        ".env"
    } else {
        ".env.example"
    };
    let destination =
        std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"))
            .join("averion.env");
    if let Err(error) = std::fs::copy(source, &destination) {
        println!("cargo:warning=failed to stage {source}: {error}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
fn embed_windows_icon() {
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon("assets/logo/averion.ico");
    resource.set("FileDescription", "Averion Launcher");
    resource.set("ProductName", "Averion Launcher");
    if let Err(error) = resource.compile() {
        println!("cargo:warning=failed to embed the Windows icon: {error}");
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn embed_windows_icon() {}
