//! The phone app on a computer, for pictures and films: `STRATA_DB=<file> strata-phone`.

#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
fn main() -> anyhow::Result<()> {
    strata::start(std::env::var("STRATA_DB")?.as_ref())
}

// A phone and a browser open the library itself.
#[cfg(any(target_os = "android", target_arch = "wasm32"))]
fn main() {}
