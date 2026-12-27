fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux")
        && std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("aarch64")
    {
        let media = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("build/media");
        println!("cargo:rustc-link-search=native={}", media.display());
        for library in ["ffshim", "avformat", "avcodec", "swresample", "avutil"] {
            println!("cargo:rustc-link-lib=static={library}");
            let path = media.join(format!("lib{library}.a"));
            println!("cargo:rerun-if-changed={}", path.display());
        }
    }
    println!("cargo:rerun-if-changed=build.rs");
}
