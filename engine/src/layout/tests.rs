use super::find;

const PLAIN: &[u8] = &[
    0x05, 0x01, 0x09, 0x02, 0xa1, 0x01, // Generic Desktop, Mouse, Collection
    0x05, 0x09, 0x19, 0x01, 0x29, 0x03, 0x15, 0x00, 0x25, 0x01, 0x95, 0x08, 0x75, 0x01, 0x81,
    0x02, // 8 button bits
    0x05, 0x01, 0x09, 0x30, 0x09, 0x31, 0x15, 0x81, 0x25, 0x7f, 0x75, 0x08, 0x95, 0x02, 0x81,
    0x06, // 8-bit X and Y
    0xc0,
];

const PACKED_WITH_ID: &[u8] = &[
    0x05, 0x01, 0x09, 0x02, 0xa1, 0x01, 0x85, 0x02, // Report ID 2
    0x09, 0x30, 0x09, 0x31, 0x16, 0x01, 0xf8, 0x26, 0xff, 0x07, 0x75, 0x0c, 0x95, 0x02, 0x81,
    0x06, // 12-bit X and Y
    0xc0,
];

fn with(descriptor: &[u8], old: &[u8], new: &[u8]) -> Vec<u8> {
    let at = descriptor.windows(old.len()).position(|bytes| bytes == old).unwrap();
    [&descriptor[..at], new, &descriptor[at + old.len()..]].concat()
}

#[test]
fn finds_x_and_y() {
    let layout = find(PLAIN).unwrap().unwrap();
    assert_eq!(layout.report_id, 0);
    assert_eq!((layout.x.bit, layout.x.size, layout.x.minimum, layout.x.maximum), (8, 8, -127, 127));
    assert_eq!((layout.y.bit, layout.y.size, layout.y.minimum, layout.y.maximum), (16, 8, -127, 127));
}

#[test]
fn counts_bits_from_the_report_id() {
    let layout = find(PACKED_WITH_ID).unwrap().unwrap();
    assert_eq!(layout.report_id, 2);
    assert_eq!((layout.x.bit, layout.x.size, layout.x.minimum, layout.x.maximum), (8, 12, -2047, 2047));
    assert_eq!((layout.y.bit, layout.y.size), (20, 12));
}

#[test]
fn absolute_devices_are_not_mice() {
    assert!(find(&with(PLAIN, &[0x81, 0x06], &[0x81, 0x02])).unwrap().is_none());
}

#[test]
fn fields_too_wide_for_the_program_are_errors() {
    assert!(find(&with(PLAIN, &[0x75, 0x08, 0x95, 0x02], &[0x75, 0x20, 0x95, 0x02])).is_err());
}
