fn main() {
    println!("cargo:rerun-if-changed=skimflare.rc");
    println!("cargo:rerun-if-changed=skimflare.ico");
    embed_resource::compile("skimflare.rc", embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
