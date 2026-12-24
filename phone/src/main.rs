//! The phone app on a computer, for pictures and films: `STRATA_DB=<file> strata-phone`.

fn main() -> anyhow::Result<()> {
    strata::start(std::env::var("STRATA_DB")?.as_ref())
}
