#[cfg(all(feature = "edition-hosted", feature = "edition-local"))]
compile_error!(
    "Features `edition-hosted` and `edition-local` are mutually exclusive; enable only one."
);

fn main() {
    #[cfg(feature = "edition-hosted")]
    let backend = orcinus_store_pg::STORE_BACKEND;
    #[cfg(not(feature = "edition-hosted"))]
    let backend = "none";

    println!(
        "worker scaffold ({}, {}, {}, backend={})",
        orcinus_core::CRATE_NAME,
        orcinus_store::CORE_CRATE,
        orcinus_sandbox::CORE_CRATE,
        backend
    );
}
