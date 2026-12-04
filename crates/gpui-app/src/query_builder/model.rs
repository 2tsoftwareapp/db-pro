use db_pro_core::application::DriverDialect;
use db_pro_core::ports::SqlDialect as _;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct BuilderTable {
    pub(super) schema: String,
    pub(super) name: String,
    pub(super) alias: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct BuilderColumn {
    pub(super) table_alias: String,
    pub(super) column: String,
    pub(super) alias: Option<String>,
    pub(super) aggregate: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct BuilderJoin {
    pub(super) table: BuilderTable,
    pub(super) left_alias: String,
    pub(super) left_column: String,
    pub(super) right_alias: String,
    pub(super) right_column: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct BuilderPredicate {
    pub(super) left_alias: String,
    pub(super) left_column: String,
    pub(super) op: String,
    pub(super) value: String,
    pub(super) is_null_check: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct BuilderOrder {
    pub(super) alias: String,
    pub(super) column: String,
    pub(super) descending: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct QueryDraft {
    pub(super) table: Option<BuilderTable>,
    pub(super) joins: Vec<BuilderJoin>,
    pub(super) columns: Vec<BuilderColumn>,
    pub(super) predicates: Vec<BuilderPredicate>,
    pub(super) order_by: Vec<BuilderOrder>,
    pub(super) select_star: bool,
    pub(super) limit: Option<u64>,
    pub(super) offset: Option<u64>,
}

impl Default for QueryDraft {
    fn default() -> Self {
        Self {
            table: None,
            joins: Vec::new(),
            columns: Vec::new(),
            predicates: Vec::new(),
            order_by: Vec::new(),
            select_star: true,
            limit: None,
            offset: None,
        }
    }
}

impl QueryDraft {
    pub(super) fn is_empty(&self) -> bool {
        self.table.is_none()
    }

    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    pub(super) fn next_alias(&self, table_name: &str) -> String {
        let base: String = table_name
            .chars()
            .filter(|character| character.is_ascii_alphanumeric())
            .take(3)
            .collect::<String>()
            .to_ascii_lowercase();
        let base = if base.is_empty() { "t".to_owned() } else { base };
        let mut suffix = 1;
        loop {
            let candidate = if suffix == 1 {
                base.clone()
            } else {
                format!("{base}{suffix}")
            };
            if self.table.as_ref().is_none_or(|table| table.alias != candidate)
                && !self.joins.iter().any(|join| join.table.alias == candidate)
            {
                return candidate;
            }
            suffix += 1;
        }
    }

    pub(super) fn generate_sql(&self, dialect: &DriverDialect) -> Result<String, String> {
        let table = self
            .table
            .as_ref()
            .ok_or_else(|| "Add a FROM table first.".to_owned())?;
        let mut sql = String::from("SELECT ");
        if self.select_star {
            sql.push('*');
        } else {
            if self.columns.is_empty() {
                return Err("Add at least one column or enable SELECT *.".to_owned());
            }
            let columns = self
                .columns
                .iter()
                .map(|column| render_column(column, dialect))
                .collect::<Result<Vec<_>, _>>()?;
            sql.push_str(&columns.join(", "));
        }
        sql.push_str(&format!(
            "\nFROM {} AS {}",
            qualify(dialect, &table.schema, &table.name),
            dialect.quote_identifier(&table.alias)
        ));
        for join in &self.joins {
            sql.push_str(&format!(
                "\nINNER JOIN {} AS {} ON {}.{} = {}.{}",
                qualify(dialect, &join.table.schema, &join.table.name),
                dialect.quote_identifier(&join.table.alias),
                dialect.quote_identifier(&join.left_alias),
                dialect.quote_identifier(&join.left_column),
                dialect.quote_identifier(&join.right_alias),
                dialect.quote_identifier(&join.right_column),
            ));
        }
        if !self.predicates.is_empty() {
            let predicates = self
                .predicates
                .iter()
                .map(|predicate| render_predicate(predicate, dialect))
                .collect::<Result<Vec<_>, _>>()?;
            sql.push_str(&format!("\nWHERE {}", predicates.join(" AND ")));
        }
        if !self.order_by.is_empty() {
            let order = self
                .order_by
                .iter()
                .map(|item| {
                    format!(
                        "{}.{}{}",
                        dialect.quote_identifier(&item.alias),
                        dialect.quote_identifier(&item.column),
                        if item.descending { " DESC" } else { " ASC" }
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            sql.push_str(&format!("\nORDER BY {order}"));
        }
        if let Some(limit) = self.limit {
            sql.push_str(&format!("\nLIMIT {limit}"));
        }
        if let Some(offset) = self.offset {
            sql.push_str(&format!("\nOFFSET {offset}"));
        }
        sql.push(';');
        Ok(sql)
    }
}

pub(super) fn split_alias_column(value: &str) -> Option<(String, String)> {
    let (alias, column) = value.trim().split_once('.')?;
    let (alias, column) = (alias.trim(), column.trim());
    if alias.is_empty() || column.is_empty() {
        return None;
    }
    Some((alias.to_owned(), column.to_owned()))
}

fn qualify(dialect: &DriverDialect, schema: &str, table: &str) -> String {
    if schema.is_empty() {
        dialect.quote_identifier(table)
    } else {
        format!(
            "{}.{}",
            dialect.quote_identifier(schema),
            dialect.quote_identifier(table)
        )
    }
}

fn render_column(column: &BuilderColumn, dialect: &DriverDialect) -> Result<String, String> {
    let reference = format!(
        "{}.{}",
        dialect.quote_identifier(&column.table_alias),
        dialect.quote_identifier(&column.column)
    );
    let expression = if let Some(aggregate) = &column.aggregate {
        let aggregate = normalize_aggregate(aggregate)?.ok_or_else(|| "Aggregate is empty.".to_owned())?;
        format!("{aggregate}({reference})")
    } else {
        reference
    };
    Ok(match &column.alias {
        Some(alias) => format!("{expression} AS {}", dialect.quote_identifier(alias)),
        None => expression,
    })
}

fn render_predicate(predicate: &BuilderPredicate, dialect: &DriverDialect) -> Result<String, String> {
    let left = format!(
        "{}.{}",
        dialect.quote_identifier(&predicate.left_alias),
        dialect.quote_identifier(&predicate.left_column)
    );
    let (op, is_null_check) = normalize_operator(&predicate.op)?;
    if predicate.is_null_check != is_null_check {
        return Err("Filter operator state is inconsistent.".to_owned());
    }
    if is_null_check {
        return Ok(format!("{left} {op}"));
    }
    Ok(format!("{left} {op} {}", quote_value(&predicate.value)))
}

pub(super) fn normalize_operator(value: &str) -> Result<(String, bool), String> {
    let operator = value.trim().to_ascii_uppercase();
    let normalized = match operator.as_str() {
        "=" => "=".to_owned(),
        "<>" | "!=" => "<>".to_owned(),
        "<" | "<=" | ">" | ">=" | "LIKE" | "IS NULL" | "IS NOT NULL" => operator.clone(),
        _ => return Err(format!("Unsupported filter operator: {}", value.trim())),
    };
    let is_null_check = matches!(normalized.as_str(), "IS NULL" | "IS NOT NULL");
    Ok((normalized, is_null_check))
}

pub(super) fn normalize_aggregate(value: &str) -> Result<Option<String>, String> {
    if value.trim().is_empty() {
        return Ok(None);
    }
    let aggregate = value.trim().to_ascii_uppercase();
    if matches!(aggregate.as_str(), "COUNT" | "SUM" | "AVG" | "MIN" | "MAX") {
        Ok(Some(aggregate))
    } else {
        Err(format!("Unsupported aggregate: {aggregate}"))
    }
}

fn quote_value(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.eq_ignore_ascii_case("null") {
        return "NULL".to_owned();
    }
    if trimmed.parse::<i64>().is_ok() || trimmed.parse::<f64>().is_ok_and(f64::is_finite) {
        return trimmed.to_owned();
    }
    format!("'{}'", value.replace('\'', "''"))
}
