//! Builds the server (../server, in Go) for the same target, where cargo-packager takes it
//! from (binaries/photo-backup-<target>), and on Windows gives the .exe its icon.

use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    build_server();
    #[cfg(windows)]
    {
        // gpui adds the manifest.
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon("icons/icon.ico")
            .set("ProductName", "Ender Backup")
            .set("FileDescription", "Ender Backup");
        resource.compile().expect("the .exe's resources");
        println!("cargo:rerun-if-changed=icons/icon.ico");
    }
}

fn build_server() {
    let var = |name: &str| env::var(name).unwrap_or_default();
    let (os, arch) = (var("CARGO_CFG_TARGET_OS"), var("CARGO_CFG_TARGET_ARCH"));
    let desktop = PathBuf::from(var("CARGO_MANIFEST_DIR"));
    let server = desktop.join("../server");
    let extension = if os == "windows" { ".exe" } else { "" };
    let out = desktop.join("binaries").join(format!("photo-backup-{}{extension}", var("TARGET")));

    let built = Command::new("go")
        .args(["build", "-trimpath", "-ldflags", "-s -w", "-o"])
        .arg(&out)
        .arg(".")
        .current_dir(&server)
        .env("GOOS", if os == "macos" { "darwin" } else { &os })
        .env(
            "GOARCH",
            match arch.as_str() {
                "x86_64" => "amd64",
                "aarch64" => "arm64",
                other => other,
            },
        )
        // cgo on macOS for native Bonjour; plain builds elsewhere.
        .env("CGO_ENABLED", if os == "macos" { "1" } else { "0" })
        .status();
    match built {
        Ok(status) if status.success() => {}
        Ok(_) => panic!("the server (../server) didn't build"),
        Err(e) => panic!("couldn't run Go, which builds the server (https://go.dev/dl): {e}"),
    }
    println!("cargo:rustc-env=SERVER_BINARY={}", out.display());
    println!("cargo:rerun-if-changed={}", server.display());
    println!("cargo:rerun-if-changed={}", out.display());
    println!("cargo:rerun-if-changed=build.rs");
}
