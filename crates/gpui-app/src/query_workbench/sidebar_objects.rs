//! Object kinds of the schema explorer and how each one reads a schema summary.

use db_pro_protocol::{UiFunctionSummary, UiSchemaSummary};

use crate::app::theme::ObjectKindToken;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) enum ObjectKind {
    #[default]
    Tables,
    Views,
    Functions,
    Triggers,
    Sequences,
    Indexes,
}

/// Name of one schema object, plus the table it belongs to when it has one.
pub(super) struct ObjectRef<'a> {
    pub(super) schema: &'a str,
    pub(super) name: &'a str,
    pub(super) table: Option<&'a str>,
}

/// How one item row reads: its name and the muted text on the right.
pub(super) struct ObjectLabel {
    pub(super) name: String,
    pub(super) tag: String,
}

impl ObjectKind {
    /// Display order of the groups in a schema.
    pub(super) const ALL: [Self; 6] = [
        Self::Tables,
        Self::Views,
        Self::Functions,
        Self::Triggers,
        Self::Sequences,
        Self::Indexes,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Tables => "Tables",
            Self::Views => "Views",
            Self::Functions => "Functions",
            Self::Triggers => "Triggers",
            Self::Sequences => "Sequences",
            Self::Indexes => "Indexes",
        }
    }

    /// Groups people browse start open; the supporting ones start closed.
    pub(super) fn open_by_default(self) -> bool {
        matches!(self, Self::Tables | Self::Views | Self::Functions)
    }

    pub(super) fn token(self) -> ObjectKindToken {
        match self {
            Self::Tables => ObjectKindToken::Table,
            Self::Views => ObjectKindToken::View,
            Self::Functions => ObjectKindToken::Function,
            Self::Triggers => ObjectKindToken::Trigger,
            Self::Sequences => ObjectKindToken::Sequence,
            Self::Indexes => ObjectKindToken::Index,
        }
    }

    pub(super) fn len(self, summary: &UiSchemaSummary) -> usize {
        match self {
            Self::Tables => summary.table_details.len(),
            Self::Views => summary.views.len(),
            Self::Functions => summary.functions.len(),
            Self::Triggers => summary.triggers.len(),
            Self::Sequences => summary.sequences.len(),
            Self::Indexes => summary.indexes.len(),
        }
    }

    pub(super) fn object_ref(self, summary: &UiSchemaSummary, index: usize) -> Option<ObjectRef<'_>> {
        let (schema, name, table) = match self {
            Self::Tables => {
                let table = summary.table_details.get(index)?;
                (&table.schema, &table.name, Some(table.name.as_str()))
            }
            Self::Views => {
                let view = summary.views.get(index)?;
                (&view.schema, &view.name, None)
            }
            Self::Functions => {
                let function = summary.functions.get(index)?;
                (&function.schema, &function.name, None)
            }
            Self::Triggers => {
                let trigger = summary.triggers.get(index)?;
                (&trigger.schema, &trigger.name, Some(trigger.table_name.as_str()))
            }
            Self::Sequences => {
                let sequence = summary.sequences.get(index)?;
                (&sequence.schema, &sequence.name, None)
            }
            Self::Indexes => {
                let index = summary.indexes.get(index)?;
                (&index.schema, &index.name, Some(index.table_name.as_str()))
            }
        };
        Some(ObjectRef { schema, name, table })
    }

    /// Row text for item `index`; tables have their own row and return `None`.
    pub(super) fn item_label(self, summary: &UiSchemaSummary, index: usize) -> Option<ObjectLabel> {
        use db_pro_core::domain::schema::RelationKind;
        let (name, tag) = match self {
            Self::Tables => return None,
            Self::Views => {
                let view = summary.views.get(index)?;
                let tag = match view.kind {
                    RelationKind::View => "view",
                    RelationKind::MaterializedView => "matview",
                    RelationKind::ForeignTable => "foreign",
                };
                (view.name.clone(), tag.to_owned())
            }
            Self::Functions => {
                let function = summary.functions.get(index)?;
                let procedure = db_pro_core::application::object_sql_templates::is_procedure(&function.routine_type);
                let tag = if procedure { "proc" } else { "fn" };
                (routine_signature(function), tag.to_owned())
            }
            Self::Triggers => {
                let trigger = summary.triggers.get(index)?;
                let tag = if trigger.enabled {
                    trigger.table_name.clone()
                } else {
                    "off".to_owned()
                };
                (trigger.name.clone(), tag)
            }
            Self::Sequences => {
                let sequence = summary.sequences.get(index)?;
                (sequence.name.clone(), sequence.data_type.clone())
            }
            Self::Indexes => {
                let index = summary.indexes.get(index)?;
                (index.name.clone(), index_tag(index.primary, index.unique).to_owned())
            }
        };
        Some(ObjectLabel { name, tag })
    }
}

pub(super) fn index_tag(primary: bool, unique: bool) -> &'static str {
    match (primary, unique) {
        (true, _) => "pk",
        (false, true) => "unique",
        (false, false) => "index",
    }
}

/// `name(arguments)`, which tells overloads apart.
pub(super) fn routine_signature(function: &UiFunctionSummary) -> String {
    format!("{}({})", function.name, function.identity_arguments)
}
