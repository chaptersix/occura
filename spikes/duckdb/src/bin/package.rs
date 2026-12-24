//! Append DuckDB's metadata to a built library: `package IN OUT PLATFORM`.
//!
//! The layout is that of scripts/append_extension_metadata.py in
//! duckdb/extension-ci-tools at v2.0-cyanoptera: a WebAssembly custom section
//! with eight fields of 32 bytes, last field first, and an empty signature.
use std::{env, fs, process::exit};

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let [input, output, platform] = args.as_slice() else {
        eprintln!("usage: package IN OUT PLATFORM");
        exit(2);
    };
    let mut file = fs::read(input).expect("the library is readable");
    // Section 0, 531 bytes: a name of 16 bytes, then 512 bytes of content.
    file.extend([0, 0x93, 0x04, 16]);
    file.extend(b"duckdb_signature");
    file.extend([0x80, 0x04]);
    let version = env!("CARGO_PKG_VERSION");
    let fields = [
        "",
        "",
        "",
        "C_STRUCT_UNSTABLE",
        version,
        "v2.0.1",
        platform,
        "4",
    ];
    for field in fields {
        let mut bytes = [0; 32];
        bytes[..field.len()].copy_from_slice(field.as_bytes());
        file.extend(bytes);
    }
    file.extend([0; 256]);
    fs::write(output, file).expect("the output is writable");
}
