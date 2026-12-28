// On Windows builds, embed the HEO icon and version information in heo.exe and heo-desktop.exe.
fn main() {
    println!("cargo:rerun-if-changed=heo.rc");
    println!("cargo:rerun-if-changed=../../assets/heo.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("heo.rc", embed_resource::NONE).manifest_optional().unwrap();
    }
}
