// Each folder may define a HID++ model, or a provider for another transport.
use std::{env, fs, path::PathBuf};
fn folders(entry: &str) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir("src/devices")
        .unwrap()
        .map(Result::unwrap)
        .filter(|e| e.path().join(entry).is_file())
        .map(|e| e.file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}
fn modules(entry: &str, names: &[String]) -> String {
    let mut out = String::new();
    for name in names {
        assert!(
            name.starts_with(|c: char| c.is_ascii_lowercase())
                && name
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        );
        out += &format!(
            "mod {name} {{ include!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/src/devices/{name}/{entry}\")); }}\n"
        );
    }
    out
}
fn main() {
    println!("cargo:rerun-if-changed=src/devices");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let models = folders("model.rs");
    let mut m = modules("model.rs", &models);
    m += "pub static MODELS:&[Model]=&[";
    for name in models {
        m += &format!("{name}::MODEL,")
    }
    m += "];";
    fs::write(out.join("models.rs"), m).unwrap();
    let providers = folders("provider.rs");
    let mut p = modules("provider.rs", &providers);
    p += "pub static PROVIDERS:&[Factory]=&[";
    for name in providers {
        p += &format!("(\"{name}\",{name}::create),")
    }
    p += "];";
    fs::write(out.join("providers.rs"), p).unwrap();
}
