//! Describes the inspector form of every kind of object and reads it back into a definition.

use std::collections::BTreeMap;

use db_pro_core::domain::connection::DriverType;
use db_pro_core::domain::table_design::ChangeOptions;
use db_pro_core::domain::table_properties::{
    ColumnSpec, ConstraintKind, ConstraintSpec, ForeignKeySpec, GrantSpec, IndexSpec, PolicySpec, TriggerSpec,
};

use super::model::{ObjectList, ObjectSpec};

mod access;
mod behavior;
mod structure;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum FieldKind {
    Text,
    /// Several lines of SQL.
    Code,
    Choice(Vec<String>),
    Check,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Field {
    pub(super) id: &'static str,
    pub(super) label: &'static str,
    pub(super) kind: FieldKind,
    pub(super) value: String,
    pub(super) placeholder: &'static str,
    pub(super) enabled: bool,
}

impl Field {
    fn text(id: &'static str, label: &'static str, value: impl Into<String>) -> Self {
        Self {
            id,
            label,
            kind: FieldKind::Text,
            value: value.into(),
            placeholder: "",
            enabled: true,
        }
    }

    fn code(id: &'static str, label: &'static str, value: impl Into<String>) -> Self {
        Self {
            kind: FieldKind::Code,
            ..Self::text(id, label, value)
        }
    }

    /// A list that always holds the current value, even one this version does not know.
    fn choice(id: &'static str, label: &'static str, value: &str, options: &[&str]) -> Self {
        let mut options: Vec<_> = options.iter().map(|&option| option.to_owned()).collect();
        if !options.iter().any(|option| option == value) {
            options.insert(0, value.to_owned());
        }
        Self {
            kind: FieldKind::Choice(options),
            ..Self::text(id, label, value)
        }
    }

    fn check(id: &'static str, label: &'static str, value: bool) -> Self {
        Self {
            kind: FieldKind::Check,
            ..Self::text(id, label, value.to_string())
        }
    }

    fn placeholder(mut self, placeholder: &'static str) -> Self {
        self.placeholder = placeholder;
        self
    }

    fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct FormValues(BTreeMap<&'static str, String>);

impl FormValues {
    pub(super) fn set(&mut self, id: &'static str, value: String) {
        self.0.insert(id, value);
    }

    fn text(&self, id: &str) -> String {
        self.0.get(id).map(|value| value.trim().to_owned()).unwrap_or_default()
    }

    fn optional(&self, id: &str) -> Option<String> {
        Some(self.text(id)).filter(|value| !value.is_empty())
    }

    pub(super) fn checked(&self, id: &str) -> bool {
        self.0.get(id).is_some_and(|value| value == "true")
    }
}

impl<'a> FromIterator<&'a Field> for FormValues {
    fn from_iter<I: IntoIterator<Item = &'a Field>>(fields: I) -> Self {
        Self(
            fields
                .into_iter()
                .map(|field| (field.id, field.value.clone()))
                .collect(),
        )
    }
}

/// What the forms need to know about the rest of the database.
#[derive(Debug, Clone)]
pub(super) struct FormContext {
    pub(super) driver: DriverType,
    /// `(schema, table)` of everything a foreign key can point at.
    pub(super) tables: Vec<(String, String)>,
    pub(super) roles: Vec<String>,
    /// Table privileges this server knows.
    pub(super) privileges: Vec<&'static str>,
}

impl FormContext {
    fn postgres(&self) -> bool {
        self.driver == DriverType::Postgres
    }
}

pub(super) fn fields(spec: &ObjectSpec, is_new: bool, context: &FormContext) -> Vec<Field> {
    match spec {
        ObjectSpec::Column(spec) => structure::column_fields(spec, is_new, context),
        ObjectSpec::Constraint(spec) => structure::constraint_fields(spec, is_new),
        ObjectSpec::ForeignKey(spec) => structure::foreign_key_fields(spec, context),
        ObjectSpec::Index(spec) => behavior::index_fields(spec, context),
        ObjectSpec::Trigger(spec) => behavior::trigger_fields(spec, context),
        ObjectSpec::Policy(spec) => access::policy_fields(spec),
        ObjectSpec::Grant(spec) => access::grant_fields(spec, is_new, context),
    }
}

/// The definition the form describes. Parts without a field are taken from `base`.
pub(super) fn read(base: &ObjectSpec, values: &FormValues, context: &FormContext) -> Result<ObjectSpec, String> {
    Ok(match base {
        ObjectSpec::Column(base) => ObjectSpec::Column(structure::read_column(base, values, context)),
        ObjectSpec::Constraint(base) => ObjectSpec::Constraint(structure::read_constraint(base, values)),
        ObjectSpec::ForeignKey(base) => ObjectSpec::ForeignKey(structure::read_foreign_key(base, values, context)?),
        ObjectSpec::Index(base) => ObjectSpec::Index(behavior::read_index(base, values, context)),
        ObjectSpec::Trigger(base) => ObjectSpec::Trigger(behavior::read_trigger(base, values, context)),
        ObjectSpec::Policy(_) => ObjectSpec::Policy(access::read_policy(values)),
        ObjectSpec::Grant(base) => ObjectSpec::Grant(access::read_grant(base, values, context)),
    })
}

pub(super) fn read_options(values: &FormValues) -> ChangeOptions {
    ChangeOptions {
        cascade: false,
        concurrently: values.checked("concurrently"),
        using: values.optional("using"),
    }
}

/// Fields that make no sense for the rest of the form are left out of it.
pub(super) fn is_visible(id: &str, values: &FormValues) -> bool {
    let kind = values.text("constraint_kind");
    let command = values.text("command");
    match id {
        "key_columns" => is_key(&kind),
        "expression" => !is_key(&kind),
        "constraint_validated" => kind == ConstraintKind::Check.sql(),
        "constraint_deferrable" => kind != ConstraintKind::Check.sql(),
        "constraint_deferred" => kind != ConstraintKind::Check.sql() && values.checked("constraint_deferrable"),
        "fk_deferred" => values.checked("fk_deferrable"),
        "policy_using" => command != "INSERT",
        "policy_check" => !matches!(command.as_str(), "SELECT" | "DELETE"),
        _ => true,
    }
}

fn is_key(kind: &str) -> bool {
    ConstraintKind::ALL
        .iter()
        .any(|candidate| candidate.uses_columns() && candidate.sql() == kind)
}

/// The starting point of a new object.
pub(super) fn blank(list: ObjectList) -> Option<ObjectSpec> {
    Some(match list {
        ObjectList::Columns => ObjectSpec::Column(ColumnSpec {
            nullable: true,
            ..ColumnSpec::default()
        }),
        ObjectList::Constraints => ObjectSpec::Constraint(ConstraintSpec {
            validated: true,
            ..ConstraintSpec::default()
        }),
        ObjectList::ForeignKeys => ObjectSpec::ForeignKey(ForeignKeySpec {
            validated: true,
            on_update: "NO ACTION".to_owned(),
            on_delete: "NO ACTION".to_owned(),
            ..ForeignKeySpec::default()
        }),
        ObjectList::Indexes => ObjectSpec::Index(IndexSpec {
            method: "btree".to_owned(),
            ..IndexSpec::default()
        }),
        ObjectList::Triggers => ObjectSpec::Trigger(TriggerSpec {
            timing: "BEFORE".to_owned(),
            events: "UPDATE".to_owned(),
            for_each_row: true,
            ..TriggerSpec::default()
        }),
        ObjectList::Policies => ObjectSpec::Policy(PolicySpec {
            permissive: true,
            command: "ALL".to_owned(),
            ..PolicySpec::default()
        }),
        ObjectList::Grants => ObjectSpec::Grant(GrantSpec::default()),
        ObjectList::Inbound | ObjectList::Statistics => return None,
    })
}

/// A name as it can be typed in a list: quoted only when it has to be.
pub(super) fn display_name(name: &str) -> String {
    let plain = !name.is_empty()
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if plain {
        name.to_owned()
    } else {
        format!("\"{}\"", name.replace('"', "\"\""))
    }
}

pub(super) fn display_names(names: &[String]) -> String {
    let names: Vec<_> = names.iter().map(|name| display_name(name)).collect();
    names.join(", ")
}

#[cfg(test)]
#[path = "tests/forms_tests.rs"]
mod tests;
