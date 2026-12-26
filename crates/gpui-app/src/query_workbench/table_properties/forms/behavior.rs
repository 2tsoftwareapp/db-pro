//! Indexes and triggers.

use db_pro_core::domain::table_properties::{IndexSpec, TriggerMode, TriggerSpec};

use super::structure::comment_field;
use super::{Field, FormContext, FormValues};

const INDEX_METHODS: [&str; 6] = ["btree", "hash", "gin", "gist", "spgist", "brin"];
const TRIGGER_MODES: [TriggerMode; 4] = [
    TriggerMode::Origin,
    TriggerMode::Disabled,
    TriggerMode::Replica,
    TriggerMode::Always,
];

pub(super) fn index_fields(spec: &IndexSpec, context: &FormContext) -> Vec<Field> {
    let mut fields = vec![Field::text("name", "Index Name", &spec.name).placeholder("idx_orders_customer_id")];
    if context.postgres() {
        fields.push(Field::choice("method", "Method", &spec.method, &INDEX_METHODS));
    }
    fields.extend([
        Field::text("keys", "Indexed Columns / Expression", &spec.keys).placeholder("customer_id, created_at DESC"),
        Field::text(
            "predicate",
            "Partial Index Predicate (WHERE)",
            spec.predicate.as_deref().unwrap_or_default(),
        )
        .placeholder("All rows"),
        Field::check("unique", "Unique index", spec.unique),
    ]);
    if context.postgres() {
        fields.push(Field::check(
            "concurrently",
            "Build without blocking writes (CONCURRENTLY)",
            true,
        ));
        fields.push(comment_field(spec.comment.as_deref()));
    }
    fields
}

pub(super) fn read_index(base: &IndexSpec, values: &FormValues, context: &FormContext) -> IndexSpec {
    let mut spec = IndexSpec {
        name: values.text("name"),
        keys: values.text("keys"),
        predicate: values.optional("predicate"),
        unique: values.checked("unique"),
        ..base.clone()
    };
    if context.postgres() {
        spec.method = values.text("method");
        spec.comment = values.optional("comment");
    }
    spec
}

pub(super) fn trigger_fields(spec: &TriggerSpec, context: &FormContext) -> Vec<Field> {
    let postgres = context.postgres();
    let mut fields = vec![
        Field::text("name", "Trigger Name", &spec.name).placeholder("trg_orders_updated_at"),
        Field::choice("timing", "Timing", &spec.timing, &["BEFORE", "AFTER"]),
        Field::text("events", "Events", &spec.events).placeholder(if postgres {
            "INSERT OR UPDATE OF status"
        } else {
            "UPDATE OF status"
        }),
    ];
    if postgres {
        let level = if spec.for_each_row { "ROW" } else { "STATEMENT" };
        fields.push(Field::choice("level", "For Each", level, &["ROW", "STATEMENT"]));
        let modes = TRIGGER_MODES.map(TriggerMode::label);
        fields.push(Field::choice("mode", "State", spec.mode.label(), &modes));
    }
    fields.push(
        Field::code(
            "condition",
            "Condition (WHEN)",
            spec.condition.as_deref().unwrap_or_default(),
        )
        .placeholder("Always"),
    );
    if postgres {
        fields.push(Field::text("action", "Function Call", &spec.action).placeholder("set_updated_at()"));
        fields.push(comment_field(spec.comment.as_deref()));
    } else {
        fields.push(Field::code("action", "Statements", &spec.action).placeholder("UPDATE t SET …;"));
    }
    fields
}

pub(super) fn read_trigger(base: &TriggerSpec, values: &FormValues, context: &FormContext) -> TriggerSpec {
    let mut spec = TriggerSpec {
        name: values.text("name"),
        timing: values.text("timing"),
        events: values.text("events"),
        condition: values.optional("condition"),
        action: values.text("action"),
        ..base.clone()
    };
    if context.postgres() {
        let mode = values.text("mode");
        spec.for_each_row = values.text("level") == "ROW";
        spec.mode = TRIGGER_MODES
            .into_iter()
            .find(|candidate| candidate.label() == mode)
            .unwrap_or(base.mode);
        spec.comment = values.optional("comment");
    }
    spec
}
