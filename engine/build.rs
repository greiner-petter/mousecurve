use libbpf_cargo::SkeletonBuilder;
use std::path::PathBuf;

/// Debian and Ubuntu keep asm/types.h here, where clang does not look when it compiles for BPF.
fn multiarch_include() -> String {
    let architecture = std::env::var("CARGO_CFG_TARGET_ARCH").expect("cargo sets CARGO_CFG_TARGET_ARCH");
    format!("-idirafter/usr/include/{architecture}-linux-gnu")
}

fn main() {
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    SkeletonBuilder::new()
        .source("bpf/mousecurve.bpf.c")
        .clang_args(["-mcpu=v3", "-Wall", &multiarch_include()])
        .build_and_generate(out.join("mousecurve.skel.rs"))
        .expect("compiling the BPF program (needs clang)");
    cc::Build::new().compiler("clang").file("bpf/host.c").warnings(true).compile("accel_host");
    println!("cargo::rerun-if-changed=bpf");
}
