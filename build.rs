fn main() {
    if std::env::var("TARGET").as_deref() == Ok("aarch64-unknown-linux-musl") {
        let media = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("build/media");
        println!("cargo:rustc-link-search=native={}", media.display());
        for library in ["ffshim", "avformat", "avcodec", "swresample", "avutil"] {
            let path = media.join(format!("lib{library}.a"));
            println!("cargo:rerun-if-changed={}", path.display());
        }
    }
    println!("cargo:rerun-if-changed=build.rs");
}
