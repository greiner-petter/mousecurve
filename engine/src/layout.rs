#[cfg(test)]
mod tests;

use crate::skel::types;
use anyhow::{anyhow, bail};
use hidreport::{Field, FieldAttributes, Report, ReportDescriptor, VariableField};

const GENERIC_DESKTOP: u16 = 0x01;
const USAGE_X: u16 = 0x30;
const USAGE_Y: u16 = 0x31;
const REPORT_BITS: usize = 64 * 8;
const MAX_FIELD_BITS: usize = 16;

fn field(field: &VariableField) -> anyhow::Result<types::field> {
    let bits = &field.bits;
    if bits.end > REPORT_BITS || !(2..=MAX_FIELD_BITS).contains(&bits.len()) {
        bail!(
            "X or Y lies beyond the first {REPORT_BITS} bits of the report, or is not 2 to {MAX_FIELD_BITS} bits wide"
        );
    }
    Ok(types::field {
        bit: bits.start as u32,
        size: bits.len() as u32,
        minimum: field.logical_minimum.into(),
        maximum: field.logical_maximum.into(),
    })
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

pub fn find(descriptor: &[u8]) -> anyhow::Result<Option<types::layout>> {
    let descriptor = ReportDescriptor::try_from(descriptor).map_err(|error| anyhow!("{error:?}"))?;
    let Some((report, x, y)) = descriptor
        .input_reports()
        .iter()
        .find_map(|report| Some((report, relative(report, USAGE_X)?, relative(report, USAGE_Y)?)))
    else {
        return Ok(None);
    };
    let report_id = report.report_id().map_or(0, |id| u8::from(id).into());
    Ok(Some(types::layout { report_id, x: field(&x)?, y: field(&y)? }))
}
