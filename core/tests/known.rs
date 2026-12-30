use mousecurve_core::config::MouseIdentity;
use mousecurve_core::known::KnownMice;
use std::fs;

fn mouse(name: &str, product: u16) -> MouseIdentity {
    MouseIdentity { name: name.to_owned(), vendor: 0x046d, product }
}

#[test]
fn a_mouse_is_new_only_once() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("mousecurve/known-mice.toml");
    let mut known = KnownMice::load(&path).unwrap();
    assert!(known.add(&mouse("Mouse", 1)));
    assert!(!known.add(&mouse("Mouse, renamed", 1)));
    known.save(&path).unwrap();

    let mut known = KnownMice::load(&path).unwrap();
    assert!(!known.add(&mouse("Mouse", 1)));
    assert!(known.add(&mouse("Mouse", 2)));
}

#[test]
fn a_damaged_file_is_an_error() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("known-mice.toml");
    fs::write(&path, "mice = 3").unwrap();
    assert!(KnownMice::load(&path).is_err());
}
