#[cfg(target_env = "musl")]
#[global_allocator]
static ALLOC: dlmalloc::GlobalDlmalloc = dlmalloc::GlobalDlmalloc;

#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
fn main() -> std::io::Result<()> {
    violetsky::device::run()
}

#[cfg(not(all(target_os = "linux", target_arch = "aarch64")))]
fn main() {
    eprintln!("Build for VioletOS with python tools/build.py. Run python tools/dev.py test for host checks.")
}
