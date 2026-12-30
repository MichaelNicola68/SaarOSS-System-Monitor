// SPDX-License-Identifier: GPL-3.0-only
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        for lib in [
            "libgtk-3.so.0",
            "libgdk-3.so.0",
            "libcairo.so.2",
            "libgobject-2.0.so.0",
            "libglib-2.0.so.0",
        ] {
            println!("cargo:rustc-link-arg=-l:{lib}");
        }
    }
}
