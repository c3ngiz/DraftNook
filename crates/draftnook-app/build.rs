//! Gives the program its icon, its version information and enough stack.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc") {
        // As much stack as programs on Linux have. Windows reserves only 1 MB, and the auto
        // layout of 100 frames inside of each other needs almost all of it.
        println!("cargo::rustc-link-arg-bins=/STACK:8388608");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|system| system == "windows") {
        // The version comes from Cargo.toml.
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/icon.ico");
        resource.set("ProductName", "DraftNook");
        resource.set("FileDescription", "DraftNook");
        resource.compile().expect("the Windows SDK is installed");
    }
}
