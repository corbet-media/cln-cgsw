fn main() {
    cgs::build::stamp();
    embed_contacts();
}

/// Copies the contacts declaration the binary embeds into `OUT_DIR`: the repository's own
/// `contacts.yaml`, or, in a copy that has none, the invented `contacts.example.yaml`.
fn embed_contacts() {
    let root = std::path::Path::new("../..");
    let own = root.join("contacts.yaml");
    let from = if own.exists() {
        own
    } else {
        root.join("contacts.example.yaml")
    };
    println!("cargo:rerun-if-changed={}", from.display());
    let out = std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR");
    std::fs::copy(&from, std::path::Path::new(&out).join("contacts.yaml"))
        .unwrap_or_else(|e| panic!("{}: {e}", from.display()));
}
