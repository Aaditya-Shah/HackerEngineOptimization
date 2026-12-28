// The installer embeds heo.exe and heo-desktop.exe. Point HEO_PAYLOAD_DIR at the folder holding them
// (target/x86_64-pc-windows-gnu/release). Without it the installer builds with an empty payload and refuses to run.
fn main() {
    println!("cargo:rerun-if-changed=setup.rc");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("setup.rc", embed_resource::NONE).manifest_optional().unwrap();
    }
    println!("cargo:rerun-if-env-changed=HEO_PAYLOAD_DIR");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let dir = std::env::var("HEO_PAYLOAD_DIR").ok();
    for name in ["heo.exe", "heo-desktop.exe"] {
        let dst = out.join(name);
        match dir.as_ref().map(|d| std::path::Path::new(d).join(name)).filter(|p| p.exists()) {
            Some(src) => { println!("cargo:rerun-if-changed={}", src.display()); std::fs::copy(&src, &dst).expect("copy payload"); }
            None => { std::fs::write(&dst, b"").unwrap(); }
        }
    }
}
