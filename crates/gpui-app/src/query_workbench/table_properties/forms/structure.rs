//! Columns, constraints and foreign keys.

use db_pro_core::application::table_design::definition_parser::parse_name_list;
use db_pro_core::application::table_design::REFERENTIAL_ACTIONS;
use db_pro_core::domain::table_properties::{ColumnSpec, ConstraintKind, ConstraintSpec, ForeignKeySpec};

use super::{display_name, display_names, Field, FormContext, FormValues};

const NO_IDENTITY: &str = "None";

pub(super) fn column_fields(spec: &ColumnSpec, is_new: bool, context: &FormContext) -> Vec<Field> {
    // SQLite can rename an existing column and nothing else.
    let free = is_new || context.postgres();
    let mut fields = vec![
        Field::text("name", "Column Name", &spec.name).placeholder("column_name"),
        Field::text("data_type", "Data Type", &spec.data_type)
            .placeholder("text")
            .enabled(free),
        Field::check("nullable", "Allow NULL", spec.nullable).enabled(free),
        Field::text(
            "default",
            if spec.generated {
                "Generation Expression"
            } else {
                "Default Expression"
            },
            spec.default.as_deref().unwrap_or_default(),
        )
        .placeholder("No default")
        .enabled(free && (is_new || !spec.generated)),
    ];
    if is_new {
        fields.push(Field::check(
            "generated",
            "Generated: compute the expression on every write",
            spec.generated,
        ));
    }
    if context.postgres() {
        let identity = spec.identity.as_deref().unwrap_or(NO_IDENTITY);
        fields.push(Field::choice(
            "identity",
            "Identity",
            identity,
            &[NO_IDENTITY, "BY DEFAULT", "ALWAYS"],
        ));
        if !is_new {
            fields.push(
                Field::text("using", "Convert Existing Values (USING)", "").placeholder("Only when the type changes"),
            );
        }
        fields.push(comment_field(spec.comment.as_deref()));
    }
    fields
}

pub(super) fn comment_field(comment: Option<&str>) -> Field {
    Field::text("comment", "Comment", comment.unwrap_or_default()).placeholder("No comment")
}

pub(super) fn read_column(base: &ColumnSpec, values: &FormValues, context: &FormContext) -> ColumnSpec {
    let mut spec = ColumnSpec {
        name: values.text("name"),
        data_type: values.text("data_type"),
        nullable: values.checked("nullable"),
        default: values.optional("default"),
        ..base.clone()
    };
    // Only a new column has this field; it is false in the base then.
    spec.generated |= values.checked("generated");
    if context.postgres() {
        spec.identity = values.optional("identity").filter(|identity| identity != NO_IDENTITY);
        spec.comment = values.optional("comment");
    }
    spec
}

pub(super) fn constraint_fields(spec: &ConstraintSpec, is_new: bool) -> Vec<Field> {
    let kinds = ConstraintKind::ALL.map(ConstraintKind::sql);
    vec![
        Field::text("name", "Constraint Name", &spec.name).placeholder("table_column_check"),
        Field::choice("constraint_kind", "Type", spec.kind.sql(), &kinds).enabled(is_new),
        Field::text("key_columns", "Columns", display_names(&spec.columns)).placeholder("customer_id, status"),
        Field::code("expression", "Expression", &spec.expression).placeholder("amount > 0"),
        Field::check("constraint_deferrable", "Deferrable", spec.deferrable),
        Field::check(
            "constraint_deferred",
            "Initially deferred (checked at commit)",
            spec.initially_deferred,
        ),
        Field::check(
            "constraint_validated",
            "Validated: existing rows are checked too",
            spec.validated,
        ),
        comment_field(spec.comment.as_deref()),
    ]
}

pub(super) fn read_constraint(base: &ConstraintSpec, values: &FormValues) -> ConstraintSpec {
    let kind = values.text("constraint_kind");
    let kind = ConstraintKind::ALL
        .into_iter()
        .find(|candidate| candidate.sql() == kind)
        .unwrap_or(base.kind);
    let check = kind == ConstraintKind::Check;
    let deferrable = !check && values.checked("constraint_deferrable");
    ConstraintSpec {
        name: values.text("name"),
        kind,
        columns: if kind.uses_columns() {
            parse_name_list(&values.text("key_columns"))
        } else {
            Vec::new()
        },
        expression: if kind.uses_columns() {
            String::new()
        } else {
            values.text("expression")
        },
        deferrable,
        initially_deferred: deferrable && values.checked("constraint_deferred"),
        validated: !check || values.checked("constraint_validated"),
        comment: values.optional("comment"),
        ..base.clone()
    }
}

fn table_label(schema: &str, table: &str) -> String {
    format!("{}.{}", display_name(schema), display_name(table))
}

pub(super) fn foreign_key_fields(spec: &ForeignKeySpec, context: &FormContext) -> Vec<Field> {
    let target = if spec.ref_table.is_empty() {
        String::new()
    } else {
        table_label(&spec.ref_schema, &spec.ref_table)
    };
    let tables: Vec<_> = context
        .tables
        .iter()
        .map(|(schema, table)| table_label(schema, table))
        .collect();
    let tables: Vec<_> = tables.iter().map(String::as_str).collect();
    vec![
        Field::text("name", "Constraint Name", &spec.name).placeholder("orders_customer_id_fkey"),
        Field::text("fk_columns", "Source Columns", display_names(&spec.columns)).placeholder("customer_id"),
        Field::choice("target", "Target Table", &target, &tables),
        Field::text("ref_columns", "Target Columns", display_names(&spec.ref_columns)).placeholder("Primary key"),
        Field::choice("on_update", "ON UPDATE", &spec.on_update, &REFERENTIAL_ACTIONS),
        Field::choice("on_delete", "ON DELETE", &spec.on_delete, &REFERENTIAL_ACTIONS),
        Field::check("fk_deferrable", "Deferrable", spec.deferrable),
        Field::check(
            "fk_deferred",
            "Initially deferred (checked at commit)",
            spec.initially_deferred,
        ),
        Field::check(
            "fk_validated",
            "Validated: existing rows are checked too",
            spec.validated,
        ),
        comment_field(spec.comment.as_deref()),
    ]
}

pub(super) fn read_foreign_key(
    base: &ForeignKeySpec,
    values: &FormValues,
    context: &FormContext,
) -> Result<ForeignKeySpec, String> {
    let target = values.text("target");
    // The current target may be missing from the loaded schema, so it is matched first.
    let current = (base.ref_schema.clone(), base.ref_table.clone());
    let (ref_schema, ref_table) = std::iter::once(&current)
        .chain(&context.tables)
        .find(|(schema, table)| !table.is_empty() && table_label(schema, table) == target)
        .cloned()
        .ok_or("Choose the target table.")?;
    let deferrable = values.checked("fk_deferrable");
    Ok(ForeignKeySpec {
        name: values.text("name"),
        columns: parse_name_list(&values.text("fk_columns")),
        ref_schema,
        ref_table,
        ref_columns: parse_name_list(&values.text("ref_columns")),
        on_update: values.text("on_update"),
        on_delete: values.text("on_delete"),
        deferrable,
        initially_deferred: deferrable && values.checked("fk_deferred"),
        validated: values.checked("fk_validated"),
        comment: values.optional("comment"),
        match_clause: base.match_clause.clone(),
    })
}
