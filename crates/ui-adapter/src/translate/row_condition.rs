//! Grid filter conditions and staged-statement previews.
use db_pro_core::application::sql_builder::{CompareOp, ConditionColumn, RowCondition};
use db_pro_core::application::MutationStatementPreview;
use db_pro_core::domain::query::{CellValue, QueryParam};
use db_pro_protocol::{UiCompareOperator, UiConditionColumn, UiRowCondition, UiStatementPreview};

use super::translate_map::{hex_encode, parse_filter_value};

/// Bind values longer than this are cut in the preview; the statement still
/// binds the whole value.
const MAX_PREVIEW_PARAM_CHARS: usize = 200;

pub(crate) fn map_row_condition(condition: UiRowCondition) -> RowCondition {
    match condition {
        UiRowCondition::Compare {
            column,
            operator,
            value,
        } => RowCondition::Compare {
            value: condition_value(&column.data_type, &value),
            column: map_column(column),
            op: map_operator(operator),
        },
        UiRowCondition::InList { column, values } => RowCondition::InList {
            values: values
                .iter()
                .map(|value| condition_value(&column.data_type, value))
                .collect(),
            column: map_column(column),
        },
        UiRowCondition::Like {
            column,
            pattern,
            case_insensitive,
        } => RowCondition::Like {
            column: map_column(column),
            pattern,
            case_insensitive,
        },
        UiRowCondition::IsNull(column) => RowCondition::IsNull(map_column(column)),
        UiRowCondition::All(parts) => RowCondition::All(parts.into_iter().map(map_row_condition).collect()),
        UiRowCondition::Any(parts) => RowCondition::Any(parts.into_iter().map(map_row_condition).collect()),
        UiRowCondition::Not(inner) => RowCondition::Not(Box::new(map_row_condition(*inner))),
    }
}

fn map_column(column: UiConditionColumn) -> ConditionColumn {
    ConditionColumn {
        name: column.name,
        data_type: column.data_type,
    }
}

fn map_operator(operator: UiCompareOperator) -> CompareOp {
    match operator {
        UiCompareOperator::Equals => CompareOp::Eq,
        UiCompareOperator::NotEquals => CompareOp::Neq,
        UiCompareOperator::LessThan => CompareOp::Lt,
        UiCompareOperator::LessThanOrEqual => CompareOp::Lte,
        UiCompareOperator::GreaterThan => CompareOp::Gt,
        UiCompareOperator::GreaterThanOrEqual => CompareOp::Gte,
    }
}

fn condition_value(data_type: &str, value: &str) -> CellValue {
    let normalized = data_type.trim().to_ascii_lowercase();
    // Both names contain "int" but hold no integer.
    if normalized.starts_with("interval") || normalized.starts_with("point") {
        return CellValue::Text(value.to_owned());
    }
    match parse_filter_value(data_type, value) {
        // An integer column compared with 1.5 stays a numeric comparison.
        CellValue::Text(text) if normalized.contains("int") && text.parse::<f64>().is_ok_and(f64::is_finite) => {
            CellValue::Decimal(text)
        }
        parsed => parsed,
    }
}

pub(crate) fn map_statement_preview(preview: MutationStatementPreview) -> UiStatementPreview {
    UiStatementPreview {
        change_index: preview.mutation_index,
        sql: preview.sql,
        params: preview.params.iter().map(preview_param).collect(),
    }
}

fn preview_param(param: &QueryParam) -> String {
    let text = match param {
        QueryParam::Null => return "NULL".to_owned(),
        QueryParam::Bool(value) => return value.to_string(),
        QueryParam::Int64(value) => return value.to_string(),
        QueryParam::Float64(value) => return value.to_string(),
        QueryParam::Decimal(value) => return value.clone(),
        QueryParam::Bytes(value) => {
            let shown = &value[..value.len().min(MAX_PREVIEW_PARAM_CHARS / 2)];
            let suffix = if shown.len() < value.len() { "…" } else { "" };
            return format!("\\x{}{suffix}", hex_encode(shown));
        }
        QueryParam::Json(value) => value.to_string(),
        QueryParam::Text(value)
        | QueryParam::Uuid(value)
        | QueryParam::DateTime(value)
        | QueryParam::Time(value)
        | QueryParam::Interval(value)
        | QueryParam::Inet(value) => value.clone(),
    };
    let mut shown: String = text.chars().take(MAX_PREVIEW_PARAM_CHARS).collect();
    if shown.len() < text.len() {
        shown.push('…');
    }
    format!("'{}'", shown.replace('\'', "''"))
}

#[cfg(test)]
#[path = "tests/row_condition_tests.rs"]
mod tests;
