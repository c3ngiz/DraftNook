//! Gives the app as much stack as programs on Linux have. Windows reserves only 1 MB, and
//! the auto layout of 100 frames inside of each other needs almost all of it.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc") {
        println!("cargo::rustc-link-arg-bins=/STACK:8388608");
    }
}
