use arrow::array::{Array, BinaryArray, BooleanArray, Float64Array, Int64Array, StringArray};
use arrow::datatypes::DataType;
use bytes::Bytes;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;

use super::*;
use crate::application::result_export::{ExportCell, ExportColumn};

const COLUMNS: [ExportColumn<'static>; 5] = [
    ExportColumn {
        name: "id",
        data_type: "int8",
        nullable: false,
    },
    ExportColumn {
        name: "score",
        data_type: "double precision",
        nullable: true,
    },
    ExportColumn {
        name: "active",
        data_type: "boolean",
        nullable: true,
    },
    ExportColumn {
        name: "note",
        data_type: "timestamptz",
        nullable: true,
    },
    ExportColumn {
        name: "blob",
        data_type: "bytea",
        nullable: true,
    },
];

fn write_rows(rows: &[[ExportCell<'static>; 5]]) -> Vec<u8> {
    let mut sink = ParquetSink::begin(Vec::new(), &COLUMNS).expect("begin");
    for row in rows {
        sink.row(row).expect("row");
    }
    sink.finish().expect("finish")
}

fn read_back(bytes: Vec<u8>) -> arrow::record_batch::RecordBatch {
    let reader = ParquetRecordBatchReaderBuilder::try_new(Bytes::from(bytes))
        .expect("open parquet")
        .build()
        .expect("build reader");
    let batches: Vec<_> = reader.map(|batch| batch.expect("batch")).collect();
    arrow::compute::concat_batches(&batches[0].schema(), &batches).expect("concat")
}

#[test]
fn schema_infers_native_types_from_column_data_type_names() {
    let bytes = write_rows(&[[
        ExportCell::Number("1"),
        ExportCell::Number("2.5"),
        ExportCell::Bool(true),
        ExportCell::Text("2024-01-01T00:00:00Z"),
        ExportCell::Bytes("\\xdeadbeef"),
    ]]);
    let batch = read_back(bytes);
    assert_eq!(batch.schema().field(0).data_type(), &DataType::Int64);
    assert_eq!(batch.schema().field(1).data_type(), &DataType::Float64);
    assert_eq!(batch.schema().field(2).data_type(), &DataType::Boolean);
    assert_eq!(
        batch.schema().field(3).data_type(),
        &DataType::Utf8,
        "no native timestamp mapping; text is kept verbatim"
    );
    assert_eq!(batch.schema().field(4).data_type(), &DataType::Binary);
}

#[test]
fn nulls_utf8_text_timestamps_and_binary_round_trip_exactly() {
    let rows = [
        [
            ExportCell::Number("1"),
            ExportCell::Number("1.5"),
            ExportCell::Bool(true),
            ExportCell::Text("2024-06-01T12:30:00Z"),
            ExportCell::Bytes("\\x48656c6c6f20e4bda0e5a5bd"),
        ],
        [
            ExportCell::Null,
            ExportCell::Null,
            ExportCell::Null,
            ExportCell::Null,
            ExportCell::Null,
        ],
    ];
    let batch = read_back(write_rows(&rows));
    assert_eq!(batch.num_rows(), 2);

    let ids = batch.column(0).as_any().downcast_ref::<Int64Array>().unwrap();
    assert_eq!(ids.value(0), 1);
    assert!(ids.is_null(1));

    let scores = batch.column(1).as_any().downcast_ref::<Float64Array>().unwrap();
    assert_eq!(scores.value(0), 1.5);
    assert!(scores.is_null(1));

    let active = batch.column(2).as_any().downcast_ref::<BooleanArray>().unwrap();
    assert!(active.value(0));
    assert!(active.is_null(1));

    let notes = batch.column(3).as_any().downcast_ref::<StringArray>().unwrap();
    assert_eq!(notes.value(0), "2024-06-01T12:30:00Z");
    assert!(notes.is_null(1));

    let blobs = batch.column(4).as_any().downcast_ref::<BinaryArray>().unwrap();
    assert_eq!(blobs.value(0), "Hello 你好".as_bytes());
    assert!(blobs.is_null(1));
}

#[test]
fn a_cell_that_does_not_fit_the_locked_column_type_becomes_null_instead_of_failing() {
    // The "id" column is locked to Int64 from its declared type; a non-numeric cell in it
    // (which a correct caller would never produce, since it comes from one database column)
    // must not corrupt the file or panic — it becomes NULL.
    let rows = [[
        ExportCell::Text("not-a-number"),
        ExportCell::Null,
        ExportCell::Null,
        ExportCell::Null,
        ExportCell::Null,
    ]];
    let batch = read_back(write_rows(&rows));
    let ids = batch.column(0).as_any().downcast_ref::<Int64Array>().unwrap();
    assert!(ids.is_null(0));
}

#[test]
fn many_rows_flush_across_more_than_one_batch_and_still_round_trip() {
    let rows: Vec<[ExportCell<'static>; 5]> = (0..(BATCH_ROWS * 2 + 7) as i64)
        .map(|_| {
            [
                ExportCell::Number("7"),
                ExportCell::Null,
                ExportCell::Null,
                ExportCell::Null,
                ExportCell::Null,
            ]
        })
        .collect();
    let batch = read_back(write_rows(&rows));
    assert_eq!(batch.num_rows(), rows.len());
    let ids = batch.column(0).as_any().downcast_ref::<Int64Array>().unwrap();
    assert!((0..rows.len()).all(|index| ids.value(index) == 7));
}
