use libbpf_cargo::SkeletonBuilder;
use std::path::PathBuf;

fn main() {
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    SkeletonBuilder::new()
        .source("bpf/mousecurve.bpf.c")
        .clang_args(["-mcpu=v3", "-Wall"])
        .build_and_generate(out.join("mousecurve.skel.rs"))
        .expect("compiling the BPF program (needs clang)");
    cc::Build::new().compiler("clang").file("bpf/host.c").warnings(true).compile("accel_host");
    println!("cargo::rerun-if-changed=bpf");
}
