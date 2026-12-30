pub mod attach;
pub mod layout;
pub mod maps;
mod session;
mod skel {
    include!(concat!(env!("OUT_DIR"), "/mousecurve.skel.rs"));
}
