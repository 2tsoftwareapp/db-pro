//! Streaming Parquet export.
//!
//! Each column's Arrow type is decided once, from the database's own column type name, before
//! any row is written — Parquet's `ArrowWriter` fixes its schema up front and cannot change it
//! mid-file. Only integers, floats and booleans get a native numeric/boolean column; every other
//! database type (text, timestamps, UUIDs, JSON, …) is written as a UTF-8 string column, which is
//! always a lossless, round-trippable representation of the value this writer receives. Binary
//! values decode from their `\x`-hex form back into a real Arrow `Binary` column. A row buffers
//! in memory only up to [`BATCH_ROWS`] at a time, then flushes into one Parquet row group, so
//! memory stays bounded regardless of how many rows the export holds in total.

use std::io::Write;
use std::sync::Arc;

use arrow::array::{ArrayRef, BinaryBuilder, BooleanBuilder, Float64Builder, Int64Builder, StringBuilder};
use arrow::datatypes::{DataType, Field, Schema, SchemaRef};
use arrow::record_batch::RecordBatch;
use parquet::arrow::ArrowWriter;
use parquet::basic::Compression;
use parquet::file::properties::WriterProperties;

use super::result_export::{unique_column_keys, ExportCell, ExportColumn};
use crate::domain::error::DbError;

/// Rows buffered before a row group is flushed to the sink.
const BATCH_ROWS: usize = 8192;

/// The Arrow type locked in for one column, chosen from its database type name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ColumnKind {
    Bool,
    Int64,
    Float64,
    Binary,
    Utf8,
}

/// Arrays, ranges and other composites arrive as text such as `{1,2,3}` or `[1,10)`, even though
/// their type names contain `int`, `float`, `bool` or `bytea`.
fn is_composite_type(lower: &str) -> bool {
    lower.starts_with('_')
        // MySQL `SET(…)`: matched at the start only, so no other name ending in "set" counts.
        || lower.starts_with("set(")
        || ["[", "array", "range", "map(", "tuple(", "enum(", "struct(", "struct<"]
            .iter()
            .any(|token| lower.contains(token))
}

/// Integers whose values can exceed `i64::MAX`.
fn is_wide_int_type(lower: &str) -> bool {
    let unsigned_big = lower.contains("unsigned") && (lower.contains("big") || lower.contains("int8"));
    unsigned_big
        || ["uint64", "ubigint", "int128", "hugeint", "int256"]
            .iter()
            .any(|token| lower.contains(token))
}

fn is_binary_type(lower: &str) -> bool {
    lower.contains("bytea") || lower.contains("blob") || lower.contains("binary")
}

fn is_float_type(lower: &str) -> bool {
    (lower.contains("float") || lower.contains("double") || lower.contains("real")) && !lower.contains("floating")
}

fn is_int_type(lower: &str) -> bool {
    lower.contains("int") && !lower.contains("interval") && !lower.contains("point")
}

impl ColumnKind {
    /// A heuristic over common driver type names; anything unrecognized stays text, which is
    /// always safe since every cell this writer sees already has a canonical text form.
    fn infer(data_type: &str) -> Self {
        let lower = data_type.to_ascii_lowercase();
        if is_composite_type(&lower) || is_wide_int_type(&lower) {
            return Self::Utf8;
        }
        if lower.contains("bool") {
            return Self::Bool;
        }
        if is_binary_type(&lower) {
            return Self::Binary;
        }
        if is_float_type(&lower) {
            return Self::Float64;
        }
        if is_int_type(&lower) {
            return Self::Int64;
        }
        Self::Utf8
    }

    fn arrow_type(self) -> DataType {
        match self {
            Self::Bool => DataType::Boolean,
            Self::Int64 => DataType::Int64,
            Self::Float64 => DataType::Float64,
            Self::Binary => DataType::Binary,
            Self::Utf8 => DataType::Utf8,
        }
    }
}

enum ColumnBuilder {
    Bool(BooleanBuilder),
    Int64(Int64Builder),
    Float64(Float64Builder),
    Binary(BinaryBuilder),
    Utf8(StringBuilder),
}

impl ColumnBuilder {
    fn new(kind: ColumnKind) -> Self {
        match kind {
            ColumnKind::Bool => Self::Bool(BooleanBuilder::new()),
            ColumnKind::Int64 => Self::Int64(Int64Builder::new()),
            ColumnKind::Float64 => Self::Float64(Float64Builder::new()),
            ColumnKind::Binary => Self::Binary(BinaryBuilder::new()),
            ColumnKind::Utf8 => Self::Utf8(StringBuilder::new()),
        }
    }

    /// Appends one cell. A cell that does not fit the column's locked type (for example a text
    /// value landing in a column inferred as numeric) becomes NULL rather than failing the
    /// export outright.
    fn append(&mut self, cell: &ExportCell<'_>) {
        match (self, cell) {
            (Self::Bool(builder), ExportCell::Bool(value)) => builder.append_value(*value),
            (Self::Int64(builder), ExportCell::Number(value)) => match value.parse::<i64>() {
                Ok(parsed) => builder.append_value(parsed),
                Err(_) => builder.append_null(),
            },
            (Self::Float64(builder), ExportCell::Number(value)) => match value.parse::<f64>() {
                Ok(parsed) => builder.append_value(parsed),
                Err(_) => builder.append_null(),
            },
            (Self::Binary(builder), ExportCell::Bytes(value)) => match decode_bytea_hex(value) {
                Some(bytes) => builder.append_value(bytes),
                None => builder.append_null(),
            },
            (Self::Utf8(builder), ExportCell::Null) => builder.append_null(),
            (Self::Utf8(builder), cell) => builder.append_value(cell_to_text(cell)),
            (Self::Bool(builder), _) => builder.append_null(),
            (Self::Int64(builder), _) => builder.append_null(),
            (Self::Float64(builder), _) => builder.append_null(),
            (Self::Binary(builder), _) => builder.append_null(),
        }
    }

    fn finish(&mut self) -> ArrayRef {
        match self {
            Self::Bool(builder) => Arc::new(builder.finish()),
            Self::Int64(builder) => Arc::new(builder.finish()),
            Self::Float64(builder) => Arc::new(builder.finish()),
            Self::Binary(builder) => Arc::new(builder.finish()),
            Self::Utf8(builder) => Arc::new(builder.finish()),
        }
    }
}

fn cell_to_text(cell: &ExportCell<'_>) -> String {
    match cell {
        ExportCell::Null => String::new(),
        ExportCell::Bool(value) => value.to_string(),
        ExportCell::Number(value) | ExportCell::Text(value) | ExportCell::Json(value) | ExportCell::Bytes(value) => {
            (*value).to_owned()
        }
    }
}

/// `\x`-prefixed hex, the same convention [`ExportCell::Bytes`] always arrives in.
fn decode_bytea_hex(value: &str) -> Option<Vec<u8>> {
    hex::decode(value.strip_prefix("\\x")?).ok()
}

/// Streams rows into a Parquet file written through `W`, one row group at a time.
pub struct ParquetSink<W: Write + Send> {
    writer: ArrowWriter<W>,
    schema: SchemaRef,
    kinds: Vec<ColumnKind>,
    builders: Vec<ColumnBuilder>,
    buffered_rows: usize,
    total_rows: u64,
}

impl<W: Write + Send> ParquetSink<W> {
    pub fn begin(out: W, columns: &[ExportColumn<'_>]) -> Result<Self, DbError> {
        let kinds: Vec<ColumnKind> = columns
            .iter()
            .map(|column| ColumnKind::infer(column.data_type))
            .collect();
        // Always nullable, regardless of what the driver reports: a cell that doesn't fit the
        // column's locked type becomes NULL (see `ColumnBuilder::append`), which would violate
        // a non-nullable field even for a column the source database declares NOT NULL.
        let fields: Vec<Field> = unique_column_keys(columns)
            .into_iter()
            .zip(&kinds)
            .map(|(name, kind)| Field::new(name, kind.arrow_type(), true))
            .collect();
        let schema: SchemaRef = Arc::new(Schema::new(fields));
        let props = WriterProperties::builder().set_compression(Compression::SNAPPY).build();
        let writer = ArrowWriter::try_new(out, Arc::clone(&schema), Some(props))
            .map_err(|error| DbError::Internal(format!("Parquet export could not start: {error}")))?;
        let builders = kinds.iter().map(|kind| ColumnBuilder::new(*kind)).collect();
        Ok(Self {
            writer,
            schema,
            kinds,
            builders,
            buffered_rows: 0,
            total_rows: 0,
        })
    }

    pub fn rows(&self) -> u64 {
        self.total_rows
    }

    pub fn row(&mut self, cells: &[ExportCell<'_>]) -> Result<(), DbError> {
        for (index, builder) in self.builders.iter_mut().enumerate() {
            builder.append(cells.get(index).unwrap_or(&ExportCell::Null));
        }
        self.buffered_rows += 1;
        self.total_rows += 1;
        if self.buffered_rows >= BATCH_ROWS {
            self.flush()?;
        }
        Ok(())
    }

    fn flush(&mut self) -> Result<(), DbError> {
        if self.buffered_rows == 0 {
            return Ok(());
        }
        let arrays: Vec<ArrayRef> = self.builders.iter_mut().map(ColumnBuilder::finish).collect();
        let batch = RecordBatch::try_new(Arc::clone(&self.schema), arrays)
            .map_err(|error| DbError::Internal(format!("Parquet row group could not be built: {error}")))?;
        self.writer
            .write(&batch)
            .map_err(|error| DbError::Internal(format!("Parquet write failed: {error}")))?;
        self.builders = self.kinds.iter().map(|kind| ColumnBuilder::new(*kind)).collect();
        self.buffered_rows = 0;
        Ok(())
    }

    pub fn finish(mut self) -> Result<W, DbError> {
        self.flush()?;
        // `ArrowWriter::into_inner` flushes any buffered Arrow batch and writes the Parquet
        // footer itself (via the inner `SerializedFileWriter::into_inner`); calling `finish`
        // first would write the footer, leaving this call to fail with "already finished".
        self.writer
            .into_inner()
            .map_err(|error| DbError::Internal(format!("Parquet export could not finish: {error}")))
    }
}

#[cfg(test)]
#[path = "tests/parquet_sink_tests.rs"]
mod tests;
