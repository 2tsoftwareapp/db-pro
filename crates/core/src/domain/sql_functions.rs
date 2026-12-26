//! Short reference for built-in SQL functions, shown when the editor hovers a
//! call. Only engines listed on an entry are documented; the signatures follow
//! the PostgreSQL and SQLite manuals.

use super::connection::DriverType;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SqlFunctionDoc {
    pub name: &'static str,
    pub signature: &'static str,
    pub returns: &'static str,
    pub summary: &'static str,
}

const fn doc(
    name: &'static str,
    signature: &'static str,
    returns: &'static str,
    summary: &'static str,
) -> SqlFunctionDoc {
    SqlFunctionDoc {
        name,
        signature,
        returns,
        summary,
    }
}

/// Same meaning in PostgreSQL and SQLite.
const SHARED: &[SqlFunctionDoc] = &[
    doc("abs", "abs(x)", "same type as x", "Absolute value."),
    doc(
        "avg",
        "avg(expression)",
        "numeric",
        "Average of the non-null input values.",
    ),
    doc(
        "coalesce",
        "coalesce(value, ...)",
        "common type of the values",
        "First argument that is not null.",
    ),
    doc(
        "count",
        "count(*) | count(expression)",
        "integer",
        "Number of rows, or of rows where the expression is not null.",
    ),
    doc(
        "dense_rank",
        "dense_rank() OVER (...)",
        "integer",
        "Rank of the current row without gaps.",
    ),
    doc(
        "first_value",
        "first_value(value) OVER (...)",
        "type of value",
        "Value from the first row of the window frame.",
    ),
    doc(
        "lag",
        "lag(value [, offset [, default]]) OVER (...)",
        "type of value",
        "Value from a row before the current row in its partition.",
    ),
    doc(
        "last_value",
        "last_value(value) OVER (...)",
        "type of value",
        "Value from the last row of the window frame.",
    ),
    doc(
        "lead",
        "lead(value [, offset [, default]]) OVER (...)",
        "type of value",
        "Value from a row after the current row in its partition.",
    ),
    doc(
        "length",
        "length(value)",
        "integer",
        "Number of characters in a text value.",
    ),
    doc("lower", "lower(text)", "text", "Text in lower case."),
    doc(
        "ltrim",
        "ltrim(text [, characters])",
        "text",
        "Text without the leading characters, spaces by default.",
    ),
    doc(
        "ntile",
        "ntile(buckets) OVER (...)",
        "integer",
        "Bucket number from 1 to the argument, dividing the partition evenly.",
    ),
    doc(
        "nullif",
        "nullif(value1, value2)",
        "type of value1",
        "Null when both values are equal, otherwise the first value.",
    ),
    doc(
        "rank",
        "rank() OVER (...)",
        "integer",
        "Rank of the current row with gaps after ties.",
    ),
    doc(
        "replace",
        "replace(text, from, to)",
        "text",
        "Text with every occurrence of one substring replaced by another.",
    ),
    doc(
        "round",
        "round(x [, digits])",
        "number",
        "Value rounded to the given number of decimal places, 0 by default.",
    ),
    doc(
        "row_number",
        "row_number() OVER (...)",
        "integer",
        "Number of the current row within its partition, from 1.",
    ),
    doc(
        "rtrim",
        "rtrim(text [, characters])",
        "text",
        "Text without the trailing characters, spaces by default.",
    ),
    doc(
        "substr",
        "substr(text, start [, count])",
        "text",
        "Part of the text from a one-based start.",
    ),
    doc(
        "trim",
        "trim(text)",
        "text",
        "Text without leading and trailing spaces.",
    ),
    doc("upper", "upper(text)", "text", "Text in upper case."),
];

const POSTGRES: &[SqlFunctionDoc] = &[
    doc(
        "age",
        "age(timestamp [, timestamp])",
        "interval",
        "Difference between two timestamps, or from midnight today.",
    ),
    doc(
        "array_agg",
        "array_agg(expression [ORDER BY ...])",
        "array",
        "Collects the input values, nulls included, into an array.",
    ),
    doc(
        "array_length",
        "array_length(array, dimension)",
        "integer",
        "Length of the requested array dimension.",
    ),
    doc(
        "bool_and",
        "bool_and(expression)",
        "boolean",
        "True when every non-null input value is true.",
    ),
    doc(
        "bool_or",
        "bool_or(expression)",
        "boolean",
        "True when any non-null input value is true.",
    ),
    doc(
        "concat",
        "concat(value, ...)",
        "text",
        "Text of all arguments joined together. Null arguments are ignored.",
    ),
    doc(
        "concat_ws",
        "concat_ws(separator, value, ...)",
        "text",
        "Arguments joined with a separator. Null arguments are ignored.",
    ),
    doc(
        "date_part",
        "date_part(field, source)",
        "double precision",
        "One field of a timestamp or interval, such as 'hour'.",
    ),
    doc(
        "date_trunc",
        "date_trunc(field, source [, time_zone])",
        "timestamp or interval",
        "Source truncated to the precision named by field, such as 'day' or 'month'.",
    ),
    doc(
        "extract",
        "extract(field FROM source)",
        "numeric",
        "One field of a date or time value.",
    ),
    doc(
        "format",
        "format(format_string, value, ...)",
        "text",
        "Text built from a template. %s inserts a value, %I an identifier and %L a literal.",
    ),
    doc(
        "gen_random_uuid",
        "gen_random_uuid()",
        "uuid",
        "New random version 4 UUID.",
    ),
    doc(
        "generate_series",
        "generate_series(start, stop [, step])",
        "set of values",
        "Rows from start to stop, separated by step.",
    ),
    doc(
        "greatest",
        "greatest(value, ...)",
        "common type of the values",
        "Largest argument. Null arguments are ignored.",
    ),
    doc(
        "json_agg",
        "json_agg(expression)",
        "json",
        "Collects the input values into a JSON array.",
    ),
    doc(
        "json_build_object",
        "json_build_object(key, value, ...)",
        "json",
        "JSON object built from alternating keys and values.",
    ),
    doc(
        "jsonb_agg",
        "jsonb_agg(expression)",
        "jsonb",
        "Collects the input values into a JSONB array.",
    ),
    doc(
        "jsonb_build_object",
        "jsonb_build_object(key, value, ...)",
        "jsonb",
        "JSONB object built from alternating keys and values.",
    ),
    doc(
        "jsonb_set",
        "jsonb_set(target, path, new_value [, create_if_missing])",
        "jsonb",
        "Target with the item at path replaced.",
    ),
    doc(
        "least",
        "least(value, ...)",
        "common type of the values",
        "Smallest argument. Null arguments are ignored.",
    ),
    doc("left", "left(text, count)", "text", "First characters of the text."),
    doc(
        "max",
        "max(expression)",
        "type of expression",
        "Largest non-null input value.",
    ),
    doc(
        "min",
        "min(expression)",
        "type of expression",
        "Smallest non-null input value.",
    ),
    doc(
        "now",
        "now()",
        "timestamp with time zone",
        "Start time of the current transaction.",
    ),
    doc(
        "percentile_cont",
        "percentile_cont(fraction) WITHIN GROUP (ORDER BY ...)",
        "double precision",
        "Interpolated value at the given fraction of the ordered input.",
    ),
    doc(
        "position",
        "position(substring IN text)",
        "integer",
        "One-based position of the substring, or 0 when it is absent.",
    ),
    doc(
        "regexp_replace",
        "regexp_replace(text, pattern, replacement [, flags])",
        "text",
        "Text with matches of a regular expression replaced.",
    ),
    doc("right", "right(text, count)", "text", "Last characters of the text."),
    doc(
        "split_part",
        "split_part(text, delimiter, index)",
        "text",
        "Field at a one-based index after splitting the text.",
    ),
    doc(
        "string_agg",
        "string_agg(value, delimiter [ORDER BY ...])",
        "text",
        "Non-null input values joined with a delimiter.",
    ),
    doc("sum", "sum(expression)", "numeric", "Sum of the non-null input values."),
    doc(
        "to_char",
        "to_char(value, format)",
        "text",
        "Date, time or number formatted with a template.",
    ),
    doc(
        "to_date",
        "to_date(text, format)",
        "date",
        "Text parsed into a date with a template.",
    ),
    doc(
        "to_timestamp",
        "to_timestamp(text, format) | to_timestamp(epoch)",
        "timestamp with time zone",
        "Text or Unix time converted to a timestamp.",
    ),
    doc(
        "unnest",
        "unnest(array)",
        "set of values",
        "One row for each array element.",
    ),
];

const SQLITE: &[SqlFunctionDoc] = &[
    doc(
        "changes",
        "changes()",
        "integer",
        "Rows changed by the latest INSERT, UPDATE or DELETE.",
    ),
    doc("date", "date(time_value, modifier, ...)", "text", "Date as YYYY-MM-DD."),
    doc(
        "datetime",
        "datetime(time_value, modifier, ...)",
        "text",
        "Date and time as YYYY-MM-DD HH:MM:SS.",
    ),
    doc(
        "group_concat",
        "group_concat(value [, separator])",
        "text",
        "Non-null input values joined with a separator, a comma by default.",
    ),
    doc(
        "hex",
        "hex(value)",
        "text",
        "Bytes of the value as upper-case hexadecimal.",
    ),
    doc(
        "ifnull",
        "ifnull(value1, value2)",
        "type of the chosen value",
        "First argument that is not null.",
    ),
    doc(
        "iif",
        "iif(condition, value1, value2)",
        "type of the chosen value",
        "First value when the condition is true, otherwise the second.",
    ),
    doc(
        "instr",
        "instr(text, substring)",
        "integer",
        "One-based position of the substring, or 0 when it is absent.",
    ),
    doc(
        "json_extract",
        "json_extract(json, path, ...)",
        "SQL value or JSON",
        "Value at a path inside a JSON document.",
    ),
    doc(
        "json_group_array",
        "json_group_array(value)",
        "JSON text",
        "Collects the input values into a JSON array.",
    ),
    doc(
        "julianday",
        "julianday(time_value, modifier, ...)",
        "real",
        "Days since noon on 24 November 4714 BC.",
    ),
    doc(
        "last_insert_rowid",
        "last_insert_rowid()",
        "integer",
        "Row id of the latest insert on this connection.",
    ),
    doc(
        "max",
        "max(expression) | max(value, value, ...)",
        "type of the value",
        "Largest input value, or the largest argument when several are given.",
    ),
    doc(
        "min",
        "min(expression) | min(value, value, ...)",
        "type of the value",
        "Smallest input value, or the smallest argument when several are given.",
    ),
    doc(
        "printf",
        "printf(format, value, ...)",
        "text",
        "Text built from a C-style template.",
    ),
    doc("random", "random()", "integer", "Pseudo-random 64-bit integer."),
    doc(
        "strftime",
        "strftime(format, time_value, modifier, ...)",
        "text",
        "Date formatted with a template such as '%Y-%m'.",
    ),
    doc(
        "sum",
        "sum(expression)",
        "integer or real",
        "Sum of the non-null input values. Null when there are none.",
    ),
    doc(
        "total",
        "total(expression)",
        "real",
        "Sum of the non-null input values. 0.0 when there are none.",
    ),
    doc(
        "typeof",
        "typeof(value)",
        "text",
        "Storage class of the value: null, integer, real, text or blob.",
    ),
];

/// Reference entry for `name`, or `None` when the engine has no documented entry.
pub fn sql_function_doc(driver: DriverType, name: &str) -> Option<&'static SqlFunctionDoc> {
    let own = match driver {
        DriverType::Postgres => POSTGRES,
        DriverType::SQLite => SQLITE,
        DriverType::Mysql | DriverType::SqlServer | DriverType::Oracle | DriverType::MongoDb | DriverType::DuckDb => {
            return None
        }
    };
    own.iter().chain(SHARED).find(|doc| doc.name.eq_ignore_ascii_case(name))
}

#[cfg(test)]
#[path = "tests/sql_functions_tests.rs"]
mod tests;
