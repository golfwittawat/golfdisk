//! Embeds the program icon and version info (Windows resources).
fn main() {
    println!("cargo:rerun-if-changed=assets/golfdisk.rc");
    println!("cargo:rerun-if-changed=assets/golfdisk.ico");
    let _ = embed_resource::compile("assets/golfdisk.rc", embed_resource::NONE).manifest_optional();
}
