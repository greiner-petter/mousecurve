use libbpf_cargo::SkeletonBuilder;
use std::path::PathBuf;

fn main() {
    let source = "bpf/mousecurve.bpf.c";
    let skeleton = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR")).join("mousecurve.skel.rs");
    SkeletonBuilder::new()
        .source(source)
        .clang_args(["-mcpu=v3", "-Wall"])
        .build_and_generate(&skeleton)
        .expect("compiling the BPF program (needs clang)");
    println!("cargo::rerun-if-changed=bpf");
}
