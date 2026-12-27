//! Compiles the C and C++ decoders for the computer. For the board ESP-IDF does it, see
//! `firmware/main/CMakeLists.txt`, with the same definitions.

use std::{env, fs, io, path::PathBuf};

const OPUS: [(&str, Option<&str>); 7] = [
    ("OPUS_BUILD", None),
    ("PACKAGE_VERSION", Some("\"1.6.1\"")),
    // Buffers on the stack get the size they need.
    ("VAR_ARRAYS", None),
    ("FIXED_POINT", None),
    ("DISABLE_FLOAT_API", None),
    ("HAVE_LRINT", None),
    ("HAVE_LRINTF", None),
];

fn main() -> io::Result<()> {
    println!("cargo::rerun-if-changed=c");
    println!("cargo::rerun-if-changed=cpp");
    if env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "none") {
        return Ok(());
    }
    cc::Build::new()
        .cpp(true)
        .std("c++20")
        .include("cpp")
        // Selects HE-AAC, as in the C++ firmware.
        .define("CONFIG_IDF_TARGET_ESP32S31", None)
        // -Wall; -Wextra only adds unused parameters of the foreign code.
        .extra_warnings(false)
        // Damaged frames make its integers overflow.
        .flag("-fwrapv")
        // Too slow for music without optimization, even on a computer.
        .opt_level(2)
        .files(["cpp/decoders.cpp", "cpp/aac_decoder/libfaad/neaacdec.cpp"])
        .compile("yoradio_aac");

    cc::Build::new().extra_warnings(false).opt_level(2).file("c/mp3.c").compile("yoradio_mp3");

    let mut opus = cc::Build::new();
    for (name, value) in OPUS {
        opus.define(name, value);
    }
    opus.includes(["c/opus/include", "c/opus/celt", "c/opus/silk", "c/opus"])
        .extra_warnings(false)
        .opt_level(2)
        .file("c/opus.c")
        .files(sources("c/opus/celt")?)
        .files(sources("c/opus/silk")?)
        .files(sources("c/opus/src")?)
        .compile("yoradio_opus");

    cc::Build::new()
        .include("c/tremor")
        .extra_warnings(false)
        // Damaged packets make its integers overflow.
        .flag("-fwrapv")
        .opt_level(2)
        .file("c/vorbis.c")
        .files(sources("c/tremor")?)
        .compile("yoradio_vorbis");
    Ok(())
}

fn sources(directory: &str) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "c") {
            files.push(path);
        }
    }
    // The order of the directory differs between computers.
    files.sort();
    Ok(files)
}
