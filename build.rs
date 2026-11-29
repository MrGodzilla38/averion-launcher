// Embeds the Averion icon into the Windows executable so Explorer, the taskbar
// shortcut and the Start menu show it. Other platforms need no build step; the
// Linux desktop entry lives under assets/linux/.
fn main() {
    println!("cargo:rerun-if-changed=assets/logo/averion.ico");
    println!("cargo:rerun-if-changed=build.rs");
    embed_windows_icon();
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
