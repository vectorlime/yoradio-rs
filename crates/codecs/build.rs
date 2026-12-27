//! Compiles the C and C++ decoders for the computer. For the board ESP-IDF does it, see
//! `firmware/main/CMakeLists.txt`, with the same definitions.

use std::{env, fs, io, path::PathBuf};

const OPUS: [(&str, Option<&str>); 6] = [
    ("OPUS_BUILD", None),
    ("PACKAGE_VERSION", Some("\"1.6.1\"")),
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
    let msvc = env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc");
    // Damaged data makes the integers of FAAD and Tremor overflow. The compiler of Microsoft has no
    // such option.
    let wrapping: &[&str] = if msvc { &[] } else { &["-fwrapv"] };

    cc::Build::new()
        .cpp(true)
        .std("c++20")
        .include("cpp")
        // Selects HE-AAC, as in the C++ firmware.
        .define("CONFIG_IDF_TARGET_ESP32S31", None)
        // -Wall; -Wextra only adds unused parameters of the foreign code.
        .extra_warnings(false)
        .flags(wrapping)
        // Too slow for music without optimization, even on a computer.
        .opt_level(2)
        .files(["cpp/decoders.cpp", "cpp/aac_decoder/libfaad/neaacdec.cpp"])
        .compile("yoradio_aac");

    cc::Build::new().extra_warnings(false).opt_level(2).file("c/mp3.c").compile("yoradio_mp3");

    let mut opus = cc::Build::new();
    for (name, value) in OPUS {
        opus.define(name, value);
    }
    // Buffers on the stack get the size they need; the compiler of Microsoft has no such arrays.
    opus.define(if msvc { "USE_ALLOCA" } else { "VAR_ARRAYS" }, None);
    opus.includes(["c/opus/include", "c/opus/celt", "c/opus/silk", "c/opus"])
        .extra_warnings(false)
        .opt_level(2)
        .file("c/opus.c")
        .files(sources("c/opus/celt")?)
        .files(sources("c/opus/silk")?)
        .files(sources("c/opus/src")?)
        .compile("yoradio_opus");

    let mut vorbis = cc::Build::new();
    if msvc {
        // For `_Thread_local`; the others know it without being told.
        vorbis.std("c11");
    }
    vorbis
        .include("c/tremor")
        .extra_warnings(false)
        .flags(wrapping)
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
