//! Pure context-menu model for the schema explorer: what each object is and what it offers.

use std::borrow::Cow;

use db_pro_core::application::object_sql_templates::{
    alter_column_sql, drop_object_sql, duplicate_routine_sql, edit_view_sql, new_function_sql, DropTarget, SqlObjectRef,
};
use db_pro_core::application::result_export::{qualified_sql_name, ExportFormat};
use db_pro_core::application::table_sql_templates::{
    table_mutation_capabilities, TableMaintenanceKind, TableMutationCapabilities, TableSqlTemplateKind,
};
use db_pro_core::domain::connection::DriverType;
use db_pro_core::domain::schema::{IndexOrigin, RelationKind};
use db_pro_protocol::{UiFunctionSummary, UiSchemaIndex, UiSchemaSummary, UiTableSummary};
use gpui_kit::assets::IconName;

use super::sidebar_model::{object_icon, table_id};
use super::sidebar_nav::SidebarCursor;
use super::sidebar_objects::{routine_signature, ObjectKind};
use crate::app::theme::ObjectKindToken;

const READ_ONLY: &str = "Read-only";
const NO_DEFINITION: &str = "No definition";

/// The explorer object a menu, shortcut or dialog acts on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum SidebarMenuTarget {
    Schema {
        name: String,
    },
    Table {
        schema: String,
        name: String,
    },
    Column {
        schema: String,
        table: String,
        name: String,
        data_type: String,
    },
    Index(Box<UiSchemaIndex>),
    ForeignKey {
        name: String,
        to_schema: String,
        to_table: String,
    },
    View {
        schema: String,
        name: String,
        kind: RelationKind,
        definition: String,
    },
    Function(Box<UiFunctionSummary>),
    Trigger {
        schema: String,
        table: String,
        name: String,
        definition: String,
    },
    Sequence {
        schema: String,
        name: String,
        definition: String,
        identity: bool,
    },
}

impl SidebarMenuTarget {
    /// `None` for folders without actions of their own, and for rows the summary no longer has.
    pub(super) fn of(cursor: &SidebarCursor, summary: &UiSchemaSummary) -> Option<Self> {
        let table = |id: &str| find_table(summary, id);
        match cursor {
            SidebarCursor::Schema(name) => Some(Self::Schema { name: name.clone() }),
            SidebarCursor::ObjectGroup { .. } | SidebarCursor::TableSection { .. } => None,
            SidebarCursor::ObjectItem { kind, index } => Self::of_object(*kind, *index, summary),
            SidebarCursor::Table(id) => table(id).map(|table| Self::Table {
                schema: table.schema.clone(),
                name: table.name.clone(),
            }),
            SidebarCursor::Column { table_id, column_index } => {
                let table = table(table_id)?;
                let column = table.columns.get(*column_index)?;
                Some(Self::Column {
                    schema: table.schema.clone(),
                    table: table.name.clone(),
                    name: column.name.clone(),
                    data_type: column.data_type.clone(),
                })
            }
            SidebarCursor::Index { index_pos, .. } => Self::of_object(ObjectKind::Indexes, *index_pos, summary),
            SidebarCursor::Trigger { trigger_index, .. } => {
                Self::of_object(ObjectKind::Triggers, *trigger_index, summary)
            }
            SidebarCursor::ForeignKey { table_id, fk_index } => {
                let key = table(table_id)?.foreign_keys.get(*fk_index)?;
                Some(Self::ForeignKey {
                    name: key.name.clone(),
                    to_schema: key.to_schema.clone(),
                    to_table: key.to_table.clone(),
                })
            }
        }
    }

    fn of_object(kind: ObjectKind, index: usize, summary: &UiSchemaSummary) -> Option<Self> {
        match kind {
            ObjectKind::Tables => summary.table_details.get(index).map(|table| Self::Table {
                schema: table.schema.clone(),
                name: table.name.clone(),
            }),
            ObjectKind::Views => summary.views.get(index).map(|view| Self::View {
                schema: view.schema.clone(),
                name: view.name.clone(),
                kind: view.kind,
                definition: view.definition.clone(),
            }),
            ObjectKind::Functions => summary
                .functions
                .get(index)
                .map(|function| Self::Function(Box::new(function.clone()))),
            ObjectKind::Triggers => summary.triggers.get(index).map(|trigger| Self::Trigger {
                schema: trigger.schema.clone(),
                table: trigger.table_name.clone(),
                name: trigger.name.clone(),
                definition: trigger.definition.clone(),
            }),
            ObjectKind::Sequences => summary.sequences.get(index).map(|sequence| Self::Sequence {
                schema: sequence.schema.clone(),
                name: sequence.name.clone(),
                definition: sequence.definition.clone(),
                identity: sequence.identity,
            }),
            ObjectKind::Indexes => summary
                .indexes
                .get(index)
                .map(|index| Self::Index(Box::new(index.clone()))),
        }
    }

    /// Label of the object type, as in the menu header and the drop dialog.
    pub(super) fn kind_label(&self) -> &'static str {
        match self {
            Self::Schema { .. } => "Schema",
            Self::Table { .. } => "Table",
            Self::Column { .. } => "Column",
            Self::Index(_) => "Index",
            Self::ForeignKey { .. } => "Foreign Key",
            Self::View {
                kind: RelationKind::MaterializedView,
                ..
            } => "Materialized View",
            Self::View {
                kind: RelationKind::ForeignTable,
                ..
            } => "Foreign Table",
            Self::View { .. } => "View",
            Self::Function(function) if is_procedure(function) => "Procedure",
            Self::Function(_) => "Function",
            Self::Trigger { .. } => "Trigger",
            Self::Sequence { .. } => "Sequence",
        }
    }

    pub(super) fn token(&self) -> ObjectKindToken {
        match self {
            Self::Schema { .. } => ObjectKindToken::Schema,
            Self::Table { .. } => ObjectKindToken::Table,
            Self::Column { .. } => ObjectKindToken::PrimaryKey,
            Self::Index(_) => ObjectKindToken::Index,
            Self::ForeignKey { .. } => ObjectKindToken::ForeignKey,
            Self::View { .. } => ObjectKindToken::View,
            Self::Function(_) => ObjectKindToken::Function,
            Self::Trigger { .. } => ObjectKindToken::Trigger,
            Self::Sequence { .. } => ObjectKindToken::Sequence,
        }
    }

    pub(super) fn icon(&self) -> IconName {
        match self {
            Self::Schema { .. } => IconName::FolderOpen,
            Self::Table { .. } => object_icon(ObjectKind::Tables),
            Self::Column { .. } => IconName::Columns3,
            Self::Index(_) => object_icon(ObjectKind::Indexes),
            Self::ForeignKey { .. } => IconName::Link2,
            Self::View { .. } => object_icon(ObjectKind::Views),
            Self::Function(_) => object_icon(ObjectKind::Functions),
            Self::Trigger { .. } => object_icon(ObjectKind::Triggers),
            Self::Sequence { .. } => object_icon(ObjectKind::Sequences),
        }
    }

    /// Readable, unquoted name for headers and messages.
    pub(super) fn title(&self) -> String {
        match self {
            Self::Schema { name } | Self::ForeignKey { name, .. } => name.clone(),
            Self::Table { schema, name } => join_name(schema, name),
            Self::Column { table, name, .. } => format!("{table}.{name}"),
            Self::Function(function) => routine_signature(function),
            Self::Index(index) => index.name.clone(),
            Self::View { name, .. } | Self::Trigger { name, .. } | Self::Sequence { name, .. } => name.clone(),
        }
    }

    /// Plain text for "Copy Name"; functions copy their signature.
    pub(super) fn copy_name(&self) -> String {
        match self {
            Self::Table { name, .. } | Self::Column { name, .. } => name.clone(),
            other => other.title(),
        }
    }

    /// Quoted name that can be pasted into SQL.
    pub(super) fn qualified_name(&self, driver: &str) -> String {
        match self {
            Self::Table { schema, name }
            | Self::View { schema, name, .. }
            | Self::Sequence { schema, name, .. }
            | Self::Trigger { schema, name, .. } => qualified_sql_name(driver, schema, name),
            Self::Index(index) => qualified_sql_name(driver, &index.schema, &index.name),
            other => other.copy_name(),
        }
    }

    pub(super) fn definition(&self) -> Option<&str> {
        let definition = match self {
            Self::View { definition, .. } | Self::Trigger { definition, .. } | Self::Sequence { definition, .. } => {
                definition
            }
            Self::Index(index) => &index.definition,
            Self::Function(function) => &function.definition,
            _ => return None,
        };
        Some(definition.trim()).filter(|definition| !definition.is_empty())
    }

    /// The `DROP` statement for this object, or why it cannot be dropped.
    pub(super) fn drop_sql(&self, driver: &str, cascade: bool) -> Result<String, String> {
        let (schema, name, target) = self.drop_parts()?;
        drop_object_sql(SqlObjectRef { driver, schema, name }, target, cascade)
    }

    pub(super) fn drop_parts(&self) -> Result<(&str, &str, DropTarget<'_>), String> {
        Ok(match self {
            Self::Schema { name } => ("", name, DropTarget::Schema),
            Self::Table { schema, name } => (schema, name, DropTarget::Table),
            Self::Column {
                schema, table, name, ..
            } => (schema, table, DropTarget::Column(name)),
            Self::Index(index) => (
                &index.schema,
                &index.name,
                DropTarget::Index {
                    table: &index.table_name,
                },
            ),
            Self::View { schema, name, kind, .. } => (schema, name, DropTarget::View(*kind)),
            Self::Function(function) => (
                &function.schema,
                &function.name,
                DropTarget::Routine {
                    routine_type: &function.routine_type,
                    identity_arguments: &function.identity_arguments,
                },
            ),
            Self::Trigger {
                schema, table, name, ..
            } => (schema, name, DropTarget::Trigger { table }),
            Self::Sequence { schema, name, .. } => (schema, name, DropTarget::Sequence),
            Self::ForeignKey { .. } => return Err("Foreign keys are dropped from the table's DDL.".to_owned()),
        })
    }

    /// Why the object cannot be dropped on its own, whatever the engine.
    fn drop_lock(&self) -> Option<&'static str> {
        match self {
            Self::Index(index) if index.primary => Some("Primary key"),
            Self::Index(index) if index.origin == IndexOrigin::UniqueConstraint => Some("Constraint"),
            Self::Sequence { identity: true, .. } => Some("Identity column"),
            _ => None,
        }
    }
}

fn is_procedure(function: &UiFunctionSummary) -> bool {
    db_pro_core::application::object_sql_templates::is_procedure(&function.routine_type)
}

fn join_name(schema: &str, name: &str) -> String {
    if schema.is_empty() {
        name.to_owned()
    } else {
        table_id(schema, name)
    }
}

pub(super) fn find_table<'a>(summary: &'a UiSchemaSummary, id: &str) -> Option<&'a UiTableSummary> {
    summary.table_details.iter().find(|table| {
        id.strip_prefix(table.schema.as_str())
            .and_then(|rest| rest.strip_prefix('.'))
            == Some(table.name.as_str())
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SidebarMenuAction {
    NewTable,
    NewView,
    NewFunction,
    SchemaDiagram,
    ExportSchemaDdl,
    OpenData,
    NewQuery,
    OpenDdl,
    Generate(TableSqlTemplateKind),
    Export(ExportFormat),
    PeekStructure,
    TogglePin,
    MoveToGroup,
    AskAgent,
    Maintain(TableMaintenanceKind),
    FilterColumn,
    ColumnStats,
    SortAscending,
    SortDescending,
    EditColumn,
    CreateIndex,
    InsertName,
    JumpToTable,
    EditView,
    RefreshMaterializedView,
    OpenDefinition,
    ExecuteRoutine,
    DuplicateRoutine,
    CopyName,
    CopyQualifiedName,
    CopyStructureTsv,
    CopyStructureMarkdown,
    Refresh,
    /// Opens the confirmation dialog; nothing is changed before the user confirms there.
    Destroy,
}

/// Icon color role. The view maps these to theme colors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MenuTint {
    Muted,
    Success,
    Danger,
    Kind(ObjectKindToken),
}

/// Keys the explorer tree handles itself, so a menu can show them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TreeShortcut {
    Open,
    Copy,
    CopyQualified,
    Refresh,
    Rename,
    Delete,
}

impl TreeShortcut {
    pub(super) fn label(self, is_macos: bool) -> String {
        let chord = |token| crate::app::keybindings::format_chord_label(token, is_macos);
        match self {
            Self::Open => (if is_macos { "↩" } else { "Enter" }).to_owned(),
            Self::Copy => chord("mod+c"),
            Self::CopyQualified => chord("mod+shift+c"),
            Self::Refresh => chord("mod+r"),
            Self::Rename => chord("f2"),
            Self::Delete => (if is_macos { "⌫" } else { "Del" }).to_owned(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SidebarMenuItem {
    pub(super) action: SidebarMenuAction,
    pub(super) label: Cow<'static, str>,
    pub(super) icon: IconName,
    pub(super) tint: MenuTint,
    pub(super) shortcut: Option<TreeShortcut>,
    /// Short reason shown in place of the shortcut; the item cannot be used.
    pub(super) disabled: Option<Cow<'static, str>>,
}

impl SidebarMenuItem {
    fn key(mut self, shortcut: TreeShortcut) -> Self {
        self.shortcut = Some(shortcut);
        self
    }

    /// Keeps the first reason when several apply.
    fn blocked(mut self, reason: Option<impl Into<Cow<'static, str>>>) -> Self {
        self.disabled = self.disabled.or_else(|| reason.map(Into::into));
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum SidebarMenuEntry {
    Item(SidebarMenuItem),
    Submenu {
        label: &'static str,
        icon: IconName,
        tint: MenuTint,
        items: Vec<SidebarMenuEntry>,
    },
    Separator,
}

impl From<SidebarMenuItem> for SidebarMenuEntry {
    fn from(item: SidebarMenuItem) -> Self {
        Self::Item(item)
    }
}

fn item(
    action: SidebarMenuAction,
    label: impl Into<Cow<'static, str>>,
    icon: IconName,
    tint: MenuTint,
) -> SidebarMenuItem {
    SidebarMenuItem {
        action,
        label: label.into(),
        icon,
        tint,
        shortcut: None,
        disabled: None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SidebarMenuContext<'a> {
    pub(super) driver: &'a str,
    pub(super) readonly: bool,
    pub(super) pinned: bool,
    /// Tables the menu acts on together; more than one opens the batch menu.
    pub(super) selected_count: usize,
}

impl SidebarMenuContext<'_> {
    fn write_block(&self) -> Option<&'static str> {
        self.readonly.then_some(READ_ONLY)
    }

    /// Reason to show when the SQL generator refused this engine.
    fn unsupported<T>(&self, sql: Result<T, String>) -> Option<String> {
        sql.err().map(|_| format!("Not in {}", self.driver))
    }
}

/// Entries for one explorer object: open and query, then copy and generate, then refresh, with
/// the destructive entry last.
pub(super) fn sidebar_menu_entries(target: &SidebarMenuTarget, ctx: SidebarMenuContext<'_>) -> Vec<SidebarMenuEntry> {
    match target {
        SidebarMenuTarget::Schema { name } => schema_entries(target, name, ctx),
        SidebarMenuTarget::Table { .. } if ctx.selected_count > 1 => batch_table_entries(ctx),
        SidebarMenuTarget::Table { .. } => table_entries(target, ctx),
        SidebarMenuTarget::Column {
            schema,
            table,
            name,
            data_type,
        } => {
            let table = SqlObjectRef {
                driver: ctx.driver,
                schema,
                name: table,
            };
            column_entries(target, ctx.unsupported(alter_column_sql(table, name, data_type)), ctx)
        }
        SidebarMenuTarget::View { .. } => view_entries(target, ctx),
        SidebarMenuTarget::Function(function) => function_entries(target, function, ctx),
        SidebarMenuTarget::ForeignKey { .. } => vec![
            item(
                SidebarMenuAction::JumpToTable,
                "Go to Referenced Table",
                IconName::Compass,
                MenuTint::Kind(ObjectKindToken::Table),
            )
            .key(TreeShortcut::Open)
            .into(),
            copy_name("Copy Constraint Name").into(),
        ],
        SidebarMenuTarget::Index(_) => definition_entries(target, "Copy Index Name", ctx),
        SidebarMenuTarget::Trigger { .. } => definition_entries(target, "Copy Trigger Name", ctx),
        SidebarMenuTarget::Sequence { .. } => definition_entries(target, "Copy Sequence Name", ctx),
    }
}

fn schema_entries(target: &SidebarMenuTarget, name: &str, ctx: SidebarMenuContext<'_>) -> Vec<SidebarMenuEntry> {
    use SidebarMenuAction as A;
    let kind = MenuTint::Kind;
    vec![
        item(
            A::NewTable,
            "New Table…",
            IconName::SquarePlus,
            kind(ObjectKindToken::Table),
        )
        .blocked(ctx.write_block())
        .into(),
        item(A::NewView, "New View…", IconName::Eye, kind(ObjectKindToken::View))
            .blocked(ctx.write_block())
            .into(),
        item(
            A::NewFunction,
            "New Function…",
            IconName::SquareFunction,
            kind(ObjectKindToken::Function),
        )
        .blocked(ctx.write_block())
        .blocked(ctx.unsupported(new_function_sql(ctx.driver, name)))
        .into(),
        SidebarMenuEntry::Separator,
        item(
            A::SchemaDiagram,
            "View Schema ER",
            IconName::Network,
            kind(ObjectKindToken::Function),
        )
        .into(),
        item(
            A::ExportSchemaDdl,
            "Export Schema DDL",
            IconName::Code,
            kind(ObjectKindToken::View),
        )
        .into(),
        copy_name("Copy Schema Name").into(),
        SidebarMenuEntry::Separator,
        refresh("Refresh Schema").into(),
        drop_item(target, "Drop Schema…", ctx).into(),
    ]
}

fn table_entries(target: &SidebarMenuTarget, ctx: SidebarMenuContext<'_>) -> Vec<SidebarMenuEntry> {
    use SidebarMenuAction as A;
    let kind = MenuTint::Kind;
    let drop_label = if table_mutation_capabilities(ctx.driver).truncate {
        "Truncate / Drop…"
    } else {
        "Empty / Drop…"
    };
    vec![
        open_data("View Data", ObjectKindToken::Table).into(),
        new_query("New Query with Table").into(),
        item(
            A::OpenDdl,
            "View / Edit DDL",
            IconName::Code,
            kind(ObjectKindToken::View),
        )
        .into(),
        SidebarMenuEntry::Separator,
        copy_qualified_name().into(),
        SidebarMenuEntry::Submenu {
            label: "Generate SQL",
            icon: IconName::Zap,
            tint: kind(ObjectKindToken::Schema),
            items: generate_items(),
        },
        export_submenu("Export Data"),
        SidebarMenuEntry::Submenu {
            label: "More",
            icon: IconName::Ellipsis,
            tint: MenuTint::Muted,
            items: table_more_items(ctx),
        },
        SidebarMenuEntry::Separator,
        refresh("Refresh").into(),
        drop_item(target, drop_label, ctx).into(),
    ]
}

fn generate_items() -> Vec<SidebarMenuEntry> {
    [
        ("SELECT …", TableSqlTemplateKind::Select),
        ("INSERT …", TableSqlTemplateKind::Insert),
        ("UPDATE …", TableSqlTemplateKind::Update),
        ("DELETE …", TableSqlTemplateKind::Delete),
    ]
    .into_iter()
    .map(|(label, kind)| {
        item(
            SidebarMenuAction::Generate(kind),
            label,
            IconName::Code,
            MenuTint::Muted,
        )
        .into()
    })
    .collect()
}

fn table_more_items(ctx: SidebarMenuContext<'_>) -> Vec<SidebarMenuEntry> {
    use SidebarMenuAction as A;
    let muted = |action, label, icon| item(action, label, icon, MenuTint::Muted);
    let mut items: Vec<SidebarMenuEntry> = vec![
        muted(A::PeekStructure, "Peek Structure", IconName::Columns3).into(),
        muted(A::SchemaDiagram, "ER Diagram", IconName::Network).into(),
        muted(A::AskAgent, "Ask Agent", IconName::Sparkles).into(),
        SidebarMenuEntry::Separator,
        copy_name("Copy Name").into(),
        muted(A::CopyStructureTsv, "Copy Structure (TSV)", IconName::Copy).into(),
        muted(A::CopyStructureMarkdown, "Copy Structure (MD)", IconName::Copy).into(),
        SidebarMenuEntry::Separator,
        muted(
            A::TogglePin,
            if ctx.pinned { "Unpin Table" } else { "Pin Table" },
            IconName::Pin,
        )
        .into(),
        muted(A::MoveToGroup, "Move to Group…", IconName::Folder).into(),
        SidebarMenuEntry::Separator,
        muted(
            A::Generate(TableSqlTemplateKind::Rename),
            "Rename Table…",
            IconName::Pencil,
        )
        .key(TreeShortcut::Rename)
        .blocked(ctx.write_block())
        .into(),
    ];
    if !ctx.readonly {
        items.extend(maintenance_submenu(ctx.driver, table_mutation_capabilities(ctx.driver)));
    }
    items
}

fn maintenance_submenu(driver: &str, caps: TableMutationCapabilities) -> Option<SidebarMenuEntry> {
    use TableMaintenanceKind as M;
    let is_pg = DriverType::from_name(driver) == Some(DriverType::Postgres);
    let items: Vec<SidebarMenuEntry> = [
        (caps.vacuum, "VACUUM…", M::Vacuum),
        (caps.vacuum && is_pg, "VACUUM ANALYZE…", M::VacuumAnalyze),
        (caps.vacuum && is_pg, "VACUUM FULL…", M::VacuumFull),
        (caps.analyze, "ANALYZE…", M::Analyze),
        (caps.optimize, "CHECK TABLE…", M::Check),
        (caps.optimize, "OPTIMIZE TABLE…", M::Optimize),
        (caps.auto_increment, "Set AUTO_INCREMENT…", M::SetAutoIncrement),
    ]
    .into_iter()
    .filter(|(supported, _, _)| *supported)
    .map(|(_, label, kind)| {
        item(
            SidebarMenuAction::Maintain(kind),
            label,
            IconName::Sparkles,
            MenuTint::Muted,
        )
        .into()
    })
    .collect();
    (!items.is_empty()).then_some(SidebarMenuEntry::Submenu {
        label: "Maintenance",
        icon: IconName::Settings,
        tint: MenuTint::Muted,
        items,
    })
}

fn batch_table_entries(ctx: SidebarMenuContext<'_>) -> Vec<SidebarMenuEntry> {
    use SidebarMenuAction as A;
    let n = ctx.selected_count;
    let muted = |action, label: String, icon| item(action, label, icon, MenuTint::Muted);
    let destroy = if table_mutation_capabilities(ctx.driver).truncate {
        format!("Truncate / Drop ({n})…")
    } else {
        format!("Empty / Drop ({n})…")
    };
    vec![
        muted(A::CopyName, format!("Copy Names ({n})"), IconName::Copy)
            .key(TreeShortcut::Copy)
            .into(),
        muted(A::CopyQualifiedName, format!("Copy Qualified ({n})"), IconName::Copy)
            .key(TreeShortcut::CopyQualified)
            .into(),
        SidebarMenuEntry::Separator,
        muted(A::TogglePin, format!("Pin Selected ({n})"), IconName::Pin).into(),
        muted(A::MoveToGroup, format!("Move to Group ({n})…"), IconName::Folder).into(),
        muted(A::AskAgent, format!("Ask Agent ({n})"), IconName::Sparkles).into(),
        SidebarMenuEntry::Separator,
        item(A::Destroy, destroy, IconName::Trash, MenuTint::Danger)
            .key(TreeShortcut::Delete)
            .blocked(ctx.write_block())
            .into(),
    ]
}

fn column_entries(
    target: &SidebarMenuTarget,
    alter_block: Option<String>,
    ctx: SidebarMenuContext<'_>,
) -> Vec<SidebarMenuEntry> {
    use SidebarMenuAction as A;
    let kind = MenuTint::Kind;
    vec![
        item(
            A::FilterColumn,
            "Filter by Column",
            IconName::Funnel,
            kind(ObjectKindToken::Table),
        )
        .into(),
        item(
            A::ColumnStats,
            "Distinct Values & Stats",
            IconName::ChartNoAxesColumn,
            MenuTint::Success,
        )
        .into(),
        SidebarMenuEntry::Submenu {
            label: "Sort Asc / Desc",
            icon: IconName::ArrowUpDown,
            tint: kind(ObjectKindToken::View),
            items: vec![
                item(
                    A::SortAscending,
                    "Ascending",
                    IconName::ArrowUpNarrowWide,
                    MenuTint::Muted,
                )
                .into(),
                item(
                    A::SortDescending,
                    "Descending",
                    IconName::ArrowDownWideNarrow,
                    MenuTint::Muted,
                )
                .into(),
            ],
        },
        SidebarMenuEntry::Separator,
        item(
            A::EditColumn,
            "Edit Type / Default",
            IconName::SlidersHorizontal,
            kind(ObjectKindToken::Function),
        )
        .blocked(ctx.write_block())
        .blocked(alter_block)
        .into(),
        item(
            A::CreateIndex,
            "Create Index…",
            IconName::TextSearch,
            kind(ObjectKindToken::Index),
        )
        .blocked(ctx.write_block())
        .into(),
        item(
            A::InsertName,
            "Insert into Query",
            IconName::TextCursorInput,
            MenuTint::Muted,
        )
        .key(TreeShortcut::Open)
        .into(),
        copy_name("Copy Column Name").into(),
        SidebarMenuEntry::Separator,
        drop_item(target, "Drop Column…", ctx).into(),
    ]
}

fn view_entries(target: &SidebarMenuTarget, ctx: SidebarMenuContext<'_>) -> Vec<SidebarMenuEntry> {
    let SidebarMenuTarget::View {
        schema,
        name,
        kind,
        definition,
    } = target
    else {
        return Vec::new();
    };
    let object = SqlObjectRef {
        driver: ctx.driver,
        schema,
        name,
    };
    let edit_block = edit_view_sql(object, *kind, definition).err().map(|_| NO_DEFINITION);
    let is_materialized_view = *kind == RelationKind::MaterializedView;
    let edit_label = if is_materialized_view {
        "Edit Materialized View Definition"
    } else {
        "Edit View Definition"
    };
    let mut entries = vec![
        open_data("Query View Data", ObjectKindToken::View).into(),
        new_query("New Query with View").into(),
        item(
            SidebarMenuAction::EditView,
            edit_label,
            IconName::Code,
            MenuTint::Kind(ObjectKindToken::Table),
        )
        .blocked(edit_block)
        .into(),
    ];
    if is_materialized_view {
        entries.push(
            item(
                SidebarMenuAction::RefreshMaterializedView,
                "Refresh Materialized View…",
                IconName::RefreshCw,
                MenuTint::Kind(ObjectKindToken::Table),
            )
            .into(),
        );
    }
    entries.extend([
        SidebarMenuEntry::Separator,
        copy_qualified_name().into(),
        export_submenu("Export View Data"),
        SidebarMenuEntry::Separator,
        refresh("Refresh").into(),
        drop_item(target, "Drop View…", ctx).into(),
    ]);
    entries
}

fn function_entries(
    target: &SidebarMenuTarget,
    function: &UiFunctionSummary,
    ctx: SidebarMenuContext<'_>,
) -> Vec<SidebarMenuEntry> {
    use SidebarMenuAction as A;
    let kind = MenuTint::Kind;
    let procedure = is_procedure(function);
    let label = |function_label: &'static str, procedure_label: &'static str| {
        if procedure {
            procedure_label
        } else {
            function_label
        }
    };
    let call_block = returns_trigger(function).then_some("Trigger only");
    let object = SqlObjectRef {
        driver: ctx.driver,
        schema: &function.schema,
        name: &function.name,
    };
    let copy_block = duplicate_routine_sql(object, &function.definition)
        .err()
        .map(|_| NO_DEFINITION);
    vec![
        item(
            A::ExecuteRoutine,
            label("Execute Function", "Execute Procedure"),
            IconName::Play,
            MenuTint::Success,
        )
        .blocked(call_block)
        .blocked(ctx.write_block())
        .into(),
        open_definition(target, kind(ObjectKindToken::Function)).into(),
        new_query("New Query with Call").blocked(call_block).into(),
        SidebarMenuEntry::Separator,
        copy_name("Copy Signature").into(),
        item(
            A::DuplicateRoutine,
            label("Duplicate Function…", "Duplicate Procedure…"),
            IconName::CopyPlus,
            kind(ObjectKindToken::Schema),
        )
        .blocked(ctx.write_block())
        .blocked(copy_block)
        .into(),
        SidebarMenuEntry::Separator,
        refresh("Refresh").into(),
        drop_item(target, label("Drop Function…", "Drop Procedure…"), ctx).into(),
    ]
}

/// PostgreSQL refuses direct calls to functions that only triggers may run.
pub(super) fn returns_trigger(function: &UiFunctionSummary) -> bool {
    matches!(
        function.data_type.to_ascii_lowercase().as_str(),
        "trigger" | "event_trigger"
    )
}

/// Menu for objects that are only read through their definition: indexes, triggers, sequences.
fn definition_entries(
    target: &SidebarMenuTarget,
    copy_label: &'static str,
    ctx: SidebarMenuContext<'_>,
) -> Vec<SidebarMenuEntry> {
    vec![
        open_definition(target, MenuTint::Kind(target.token())).into(),
        SidebarMenuEntry::Separator,
        copy_name(copy_label).into(),
        SidebarMenuEntry::Separator,
        refresh("Refresh").into(),
        drop_item(target, format!("Drop {}…", target.kind_label()), ctx).into(),
    ]
}

fn open_data(label: &'static str, token: ObjectKindToken) -> SidebarMenuItem {
    item(
        SidebarMenuAction::OpenData,
        label,
        IconName::Table2,
        MenuTint::Kind(token),
    )
    .key(TreeShortcut::Open)
}

fn new_query(label: &'static str) -> SidebarMenuItem {
    item(
        SidebarMenuAction::NewQuery,
        label,
        IconName::SquarePen,
        MenuTint::Kind(ObjectKindToken::Function),
    )
}

fn open_definition(target: &SidebarMenuTarget, tint: MenuTint) -> SidebarMenuItem {
    item(
        SidebarMenuAction::OpenDefinition,
        "Open Definition",
        IconName::Code,
        tint,
    )
    .key(TreeShortcut::Open)
    .blocked(target.definition().is_none().then_some(NO_DEFINITION))
}

fn copy_name(label: &'static str) -> SidebarMenuItem {
    item(SidebarMenuAction::CopyName, label, IconName::Copy, MenuTint::Muted).key(TreeShortcut::Copy)
}

fn copy_qualified_name() -> SidebarMenuItem {
    item(
        SidebarMenuAction::CopyQualifiedName,
        "Copy Qualified Name",
        IconName::Copy,
        MenuTint::Muted,
    )
    .key(TreeShortcut::CopyQualified)
}

fn refresh(label: &'static str) -> SidebarMenuItem {
    item(SidebarMenuAction::Refresh, label, IconName::RefreshCw, MenuTint::Muted).key(TreeShortcut::Refresh)
}

fn export_submenu(label: &'static str) -> SidebarMenuEntry {
    SidebarMenuEntry::Submenu {
        label,
        icon: IconName::Download,
        tint: MenuTint::Success,
        items: super::export::WORKBENCH_EXPORT_FORMATS
            .into_iter()
            .map(|format| {
                item(
                    SidebarMenuAction::Export(format),
                    format.label(),
                    IconName::FileOutput,
                    MenuTint::Muted,
                )
                .into()
            })
            .collect(),
    }
}

fn drop_item(
    target: &SidebarMenuTarget,
    label: impl Into<Cow<'static, str>>,
    ctx: SidebarMenuContext<'_>,
) -> SidebarMenuItem {
    item(SidebarMenuAction::Destroy, label, IconName::Trash, MenuTint::Danger)
        .key(TreeShortcut::Delete)
        .blocked(ctx.write_block())
        .blocked(target.drop_lock())
        .blocked(ctx.unsupported(target.drop_sql(ctx.driver, false)))
}

/// The item for `action` anywhere in `entries`, submenus included.
pub(super) fn find_menu_item(entries: &[SidebarMenuEntry], action: SidebarMenuAction) -> Option<&SidebarMenuItem> {
    entries.iter().find_map(|entry| match entry {
        SidebarMenuEntry::Item(item) => (item.action == action).then_some(item),
        SidebarMenuEntry::Submenu { items, .. } => find_menu_item(items, action),
        SidebarMenuEntry::Separator => None,
    })
}

pub(super) fn ask_agent_table_prompt(schema: &str, table: &str) -> String {
    let name = if schema.is_empty() {
        table.to_owned()
    } else {
        format!("{schema}.{table}")
    };
    format!("Explain table {name}: its columns, keys, and how it relates to other tables.")
}

pub(super) fn select_rows_sql(driver: &str, schema: &str, table: &str) -> String {
    let target = qualified_sql_name(driver, schema, table);
    match DriverType::from_name(driver) {
        Some(DriverType::Oracle) => format!("SELECT * FROM {target} FETCH FIRST 100 ROWS ONLY;"),
        Some(DriverType::SqlServer) => format!("SELECT TOP 100 * FROM {target};"),
        _ => format!("SELECT * FROM {target} LIMIT 100;"),
    }
}

#[cfg(test)]
#[path = "tests/sidebar_menu_model_tests.rs"]
mod tests;
