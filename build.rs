//! Link prebuilt VT: static on macOS, dynamic on Windows. No native builds.
use std::{env, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let target = env::var("TARGET").expect("Cargo TARGET");
    let (windows, relative_directory) = match target.as_str() {
        "aarch64-apple-darwin" | "x86_64-apple-darwin" => {
            (false, "macos/ghostty-vt.xcframework/macos-arm64_x86_64")
        }
        "x86_64-pc-windows-gnu" | "x86_64-pc-windows-msvc" => (
            true,
            "windows_x86_64/ghostty-vt-1.0.2-x86_64-windows-gnu/lib",
        ),
        "aarch64-pc-windows-gnullvm" | "aarch64-pc-windows-msvc" => (
            true,
            "windows_arm64/ghostty-vt-1.0.2-aarch64-windows-gnu/lib",
        ),
        _ => panic!("unsupported Ghostty library target: {target}"),
    };
    let directory =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("Cargo manifest directory"))
            .join("target/ghostty/1.0.2")
            .join(relative_directory);
    let library = directory.join(if windows {
        "ghostty-vt.lib"
    } else {
        "libghostty-vt.a"
    });
    assert!(
        library.is_file(),
        "missing library: {}; load `source do.nu` and run `build` to prepare it",
        library.display()
    );
    println!("cargo:rerun-if-changed={}", library.display());
    println!("cargo:rustc-link-search=native={}", directory.display());
    if windows {
        println!("cargo:rustc-link-lib=dylib=ghostty-vt");
    } else {
        println!("cargo:rustc-link-lib=static=ghostty-vt");
        println!("cargo:rustc-link-lib=System");
    }
}
