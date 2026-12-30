use mousecurve_engine::layout::find;

const RELATIVE: u8 = 0x06;
const ABSOLUTE: u8 = 0x02;

fn mouse(report_id: Option<u8>, size: u8, kind: u8) -> Vec<u8> {
    let maximum = (1i32 << (size.min(31) - 1)) - 1;
    let generic_desktop_mouse_collection = [0x05, 0x01, 0x09, 0x02, 0xa1, 0x01];
    let end_collection = [0xc0];
    let mut descriptor = generic_desktop_mouse_collection.to_vec();
    if let Some(id) = report_id {
        descriptor.extend([0x85, id]);
    }
    let eight_buttons =
        [0x05, 0x09, 0x19, 0x01, 0x29, 0x08, 0x15, 0x00, 0x25, 0x01, 0x95, 0x08, 0x75, 0x01, 0x81, 0x02];
    descriptor.extend(eight_buttons);
    let x_and_y = [0x05, 0x01, 0x09, 0x30, 0x09, 0x31];
    descriptor.extend(x_and_y);
    let (logical_minimum, logical_maximum) = (0x17, 0x27);
    descriptor.push(logical_minimum);
    descriptor.extend((-maximum).to_le_bytes());
    descriptor.push(logical_maximum);
    descriptor.extend(maximum.to_le_bytes());
    let two_fields = [0x75, size, 0x95, 0x02, 0x81, kind];
    descriptor.extend(two_fields);
    descriptor.extend(end_collection);
    descriptor
}

#[test]
fn finds_relative_x_and_y_of_every_size() {
    for report_id in [None, Some(2)] {
        for size in 2..=16 {
            let layout = find(&mouse(report_id, size, RELATIVE)).unwrap().unwrap();
            let id_bits = if report_id.is_some() { 8 } else { 0 };
            let maximum = (1 << (size - 1)) - 1;
            assert_eq!(layout.report_id, u32::from(report_id.unwrap_or(0)));
            for (field, bit) in [(layout.x, id_bits + 8), (layout.y, id_bits + 8 + u32::from(size))] {
                assert_eq!(
                    (field.bit, field.size, field.minimum, field.maximum),
                    (bit, u32::from(size), -maximum, maximum)
                );
            }
        }
    }
}

#[test]
fn rejects_sizes_the_program_cannot_read_and_absolute_devices() {
    for size in [1, 17, 32] {
        assert!(find(&mouse(None, size, RELATIVE)).is_err(), "{size} bits");
    }
    assert!(find(&mouse(None, 16, ABSOLUTE)).unwrap().is_none());
}
