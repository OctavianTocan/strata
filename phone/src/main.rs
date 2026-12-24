//! The same app in a window, on a computer.

#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
fn main() -> anyhow::Result<()> {
    strata::start()
}

// A phone and a browser open the library itself.
#[cfg(any(target_os = "android", target_arch = "wasm32"))]
fn main() {}
