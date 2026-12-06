use db_pro_core::domain::error::DbError;
use db_pro_core::domain::query::{CellValue, ColumnMeta, QueryParam, Row};
use rusqlite::types::{ToSql, ValueRef};

pub fn to_rusqlite_params(params: &[QueryParam]) -> Vec<Box<dyn ToSql>> {
    params
        .iter()
        .map(|p| -> Box<dyn ToSql> {
            match p {
                QueryParam::Null => Box::new(rusqlite::types::Null),
                QueryParam::Bool(v) => Box::new(*v),
                QueryParam::Int64(v) => Box::new(*v),
                QueryParam::Float64(v) => Box::new(*v),
                QueryParam::Decimal(v) => Box::new(v.clone()),
                QueryParam::Text(v) => Box::new(v.clone()),
                QueryParam::Bytes(v) => Box::new(v.clone()),
                QueryParam::Uuid(v) => Box::new(v.clone()),
                QueryParam::DateTime(v) => Box::new(v.clone()),
                QueryParam::Time(v) => Box::new(v.clone()),
                QueryParam::Interval(v) => Box::new(v.clone()),
                QueryParam::Inet(v) => Box::new(v.clone()),
                QueryParam::Json(v) => Box::new(v.to_string()),
            }
        })
        .collect()
}

pub fn map_row_to_cells(row: &rusqlite::Row) -> Result<Vec<CellValue>, DbError> {
    let mut cells = Vec::new();
    for i in 0..row.as_ref().column_count() {
        let value = row.get_ref(i).map_err(crate::error::from_rusqlite)?;
        let cell = match value {
            ValueRef::Null => CellValue::Null,
            ValueRef::Integer(v) => CellValue::Int64(v),
            ValueRef::Real(v) => CellValue::Float64(v),
            ValueRef::Text(v) => CellValue::Text(String::from_utf8_lossy(v).into_owned()),
            ValueRef::Blob(v) => CellValue::Bytes(v.to_vec()),
        };
        cells.push(cell);
    }
    Ok(cells)
}

pub fn extract_columns_with_declared(stmt: &rusqlite::Statement) -> (Vec<ColumnMeta>, Vec<bool>) {
    let columns: Vec<_> = stmt.columns().collect();
    let mut metas = Vec::with_capacity(columns.len());
    let mut declared = Vec::with_capacity(columns.len());
    for col in &columns {
        let decl = col.decl_type();
        declared.push(decl.is_some());
        metas.push(ColumnMeta {
            name: col.name().to_string(),
            data_type: decl.unwrap_or("TEXT").to_string(),
            nullable: true,
        });
    }
    (metas, declared)
}

pub fn refine_inferred_column_types(columns: &mut [ColumnMeta], declared: &[bool], rows: &[Row]) {
    for (col_idx, col) in columns.iter_mut().enumerate() {
        if declared.get(col_idx).copied().unwrap_or(true) {
            continue;
        }
        if let Some(inferred) = infer_column_type(rows, col_idx) {
            col.data_type = inferred.to_owned();
        }
    }
}

fn infer_column_type(rows: &[Row], col_idx: usize) -> Option<&'static str> {
    let mut saw_int = false;
    let mut saw_real = false;
    let mut saw_blob = false;
    for row in rows {
        let Some(cell) = row.0.get(col_idx) else {
            continue;
        };
        match cell {
            CellValue::Null => {}
            CellValue::Int64(_) | CellValue::Bool(_) => saw_int = true,
            CellValue::Float64(_) => saw_real = true,
            CellValue::Bytes(_) => saw_blob = true,
            _ => return Some("TEXT"),
        }
    }
    match (saw_int, saw_real, saw_blob) {
        (true, false, false) => Some("INTEGER"),
        (_, true, false) => Some("REAL"),
        (false, false, true) => Some("BLOB"),
        _ => None,
    }
}
