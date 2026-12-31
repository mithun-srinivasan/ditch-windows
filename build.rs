//! Gives `ditch-windows.exe` its icon, and the name and version that Windows
//! shows in the file's properties. Other systems have no such thing.

/// Runs before the program is compiled.
fn main() -> std::io::Result<()> {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=assets/icon.ico");
    // Ask for the target: the ARM64 version is built on an x64 machine.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("assets/icon.ico")
            .compile()?;
    }
    Ok(())
}
