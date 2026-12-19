use anyhow::{anyhow, bail};
use hidreport::{Field, FieldAttributes, Report, ReportDescriptor, VariableField};

const GENERIC_DESKTOP: u16 = 0x01;
const USAGE_X: u16 = 0x30;
const USAGE_Y: u16 = 0x31;
const REPORT_BITS: usize = 64 * 8;
const MAX_FIELD_BITS: usize = 16;

pub struct Layout {
    pub report_id: u8,
    pub x: VariableField,
    pub y: VariableField,
}

fn relative(report: &impl Report, usage: u16) -> Option<VariableField> {
    report.fields().iter().find_map(|field| match field {
        Field::Variable(variable)
            if u16::from(variable.usage.usage_page) == GENERIC_DESKTOP
                && u16::from(variable.usage.usage_id) == usage
                && variable.is_relative() =>
        {
            Some(variable.clone())
        }
        _ => None,
    })
}

/// None for devices without relative X and Y, like keyboards and tablets.
pub fn find(descriptor: &[u8]) -> anyhow::Result<Option<Layout>> {
    let descriptor = ReportDescriptor::try_from(descriptor).map_err(|error| anyhow!("{error:?}"))?;
    let Some(layout) = descriptor.input_reports().iter().find_map(|report| {
        let (x, y) = (relative(report, USAGE_X)?, relative(report, USAGE_Y)?);
        Some(Layout { report_id: report.report_id().map_or(0, u8::from), x, y })
    }) else {
        return Ok(None);
    };
    if [&layout.x, &layout.y]
        .iter()
        .any(|field| field.bits.end > REPORT_BITS || field.bits.len() > MAX_FIELD_BITS || field.bits.len() < 2)
    {
        bail!(
            "X or Y lies beyond the first {REPORT_BITS} bits of the report, or is not 2 to {MAX_FIELD_BITS} bits wide"
        );
    }
    Ok(Some(layout))
}
