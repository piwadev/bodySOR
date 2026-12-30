fn main() {
    let ver = std::fs::read_to_string("../../VERSION")
        .unwrap_or_else(|_| "0.01".to_string())
        .trim()
        .to_string();
    println!("cargo:rustc-env=BODYSOR_VERSION=v{ver}");
    let repo = std::env::var("BODYSOR_UPDATE_REPO").unwrap_or_else(|_| "piwadev/bodySOR".to_string());
    println!("cargo:rustc-env=BODYSOR_UPDATE_REPO={repo}");
    println!("cargo:rerun-if-changed=../../VERSION");
    println!("cargo:rerun-if-changed=../../CHANGELOG.md");
    println!("cargo:rerun-if-changed=../../target/release/bodySOR.dll");
}
