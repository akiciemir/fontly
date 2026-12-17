fn main() {
    println!("cargo:rerun-if-changed=assets/fontly.rc");
    println!("cargo:rerun-if-changed=assets/fontly.ico");
    if std::path::Path::new("assets/fontly.ico").exists() {
        embed_resource::compile("assets/fontly.rc", embed_resource::NONE)
            .manifest_optional()
            .unwrap();
    }
}
