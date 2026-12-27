use std::{env, path::Path};

use anyhow::{Context, Result};

fn main() -> Result<()> {
    println!("cargo::rerun-if-env-changed=IDF_COMPILE_COMMANDS");
    let commands = env::var("IDF_COMPILE_COMMANDS")
        .context("IDF_COMPILE_COMMANDS is not set: use scripts/build.sh or scripts/check.sh")?;
    let header = Path::new(&env::var("CARGO_MANIFEST_DIR")?).join("../main/bindings.h");
    let out = Path::new(&env::var("OUT_DIR")?).join("bindings.rs");
    println!("cargo::rerun-if-changed={commands}");
    println!("cargo::rerun-if-changed={}", header.display());
    idf_bindings::generate(Path::new(&commands), &header, &out)
}
