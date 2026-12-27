use crate::app::tokens;
use crate::ui::{keyed_label, scoped};
use db_pro_protocol::{UiCheckConstraint, UiTableColumn, UiTableForeignKey, UiTableIndex, UiTableInfo};
use gpui_kit::component::{label::Label, scroll::ScrollableElement as _, ActiveTheme as _};
use gpui_kit::InteractiveElement as _;
use gpui_kit::SharedString;
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Styled as _};

use super::{table_data_preview::TableDataPreview, QueryWorkbench};

pub(super) fn render_table_structure(preview: &TableDataPreview, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let content = if let Some(error) = &preview.table_info_error {
        structure_message(&format!("Could not load table structure: {error}"), cx)
    } else if preview.table_info_request.is_some() {
        structure_message("Loading table structure…", cx)
    } else if let Some(info) = &preview.table_info {
        render_details(info, cx)
    } else {
        structure_message("Table structure is unavailable.", cx)
    };

    div()
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scrollbar()
        .p_2()
        .child(content)
        .into_any_element()
}

fn render_details(info: &UiTableInfo, cx: &Context<QueryWorkbench>) -> AnyElement {
    let mut groups = vec![detail_group(
        &format!("Columns · {}", info.columns.len()),
        info.columns.iter().map(column_details).collect(),
        cx,
    )];

    if let Some(primary_key) = &info.primary_key {
        groups.push(detail_group("Primary key", vec![primary_key.join(", ")], cx));
    }
    groups.push(detail_group(
        &format!("Indexes · {}", info.indexes.len()),
        info.indexes.iter().map(index_details).collect(),
        cx,
    ));
    groups.push(detail_group(
        &format!("Foreign keys · {}", info.foreign_keys.len()),
        info.foreign_keys.iter().map(foreign_key_details).collect(),
        cx,
    ));
    groups.push(detail_group(
        &format!("Check constraints · {}", info.check_constraints.len()),
        info.check_constraints.iter().map(check_details).collect(),
        cx,
    ));

    div().flex().flex_col().gap_2().children(groups).into_any_element()
}

fn detail_group(title: &str, entries: Vec<String>, cx: &Context<QueryWorkbench>) -> AnyElement {
    let rows = if entries.is_empty() {
        vec!["None".to_owned()]
    } else {
        entries
    };
    div()
        .id(SharedString::from(title.to_owned()))
        .flex()
        .flex_col()
        .gap_1()
        .child(Label::new(title.to_owned()))
        .children(rows.into_iter().enumerate().map(|(index, row)| {
            let line = div()
                .text_size(tokens::text_caption())
                .text_color(cx.theme().muted_foreground)
                .child(keyed_label(row).text_color(cx.theme().muted_foreground));
            scoped(("structure-row", index), line)
        }))
        .into_any_element()
}

fn column_details(column: &UiTableColumn) -> String {
    let mut details = vec![column.data_type.clone()];
    details.push(if column.nullable {
        "nullable".to_owned()
    } else {
        "required".to_owned()
    });
    if column.is_primary_key {
        details.push("primary key".to_owned());
    }
    format!("{} · {}", column.name, details.join(" · "))
}

fn index_details(index: &UiTableIndex) -> String {
    let columns = if index.columns.is_empty() {
        index.definition.trim().to_owned()
    } else {
        index.columns.join(", ")
    };
    let mut details = Vec::new();
    if !columns.is_empty() {
        details.push(columns);
    }
    if index.unique {
        details.push("unique".to_owned());
    }
    if !index.method.is_empty() {
        details.push(index.method.clone());
    }
    if !index.include_columns.is_empty() {
        details.push(format!("includes {}", index.include_columns.join(", ")));
    }
    if let Some(predicate) = &index.predicate {
        details.push(format!("where {predicate}"));
    }
    if details.is_empty() {
        index.name.clone()
    } else {
        format!("{} · {}", index.name, details.join(" · "))
    }
}

fn foreign_key_details(foreign_key: &UiTableForeignKey) -> String {
    format!(
        "{} · ({}) → {}.{} ({}) · update {} · delete {}",
        foreign_key.name,
        foreign_key.from_columns.join(", "),
        foreign_key.to_schema,
        foreign_key.to_table,
        foreign_key.to_columns.join(", "),
        foreign_key.on_update,
        foreign_key.on_delete,
    )
}

fn check_details(constraint: &UiCheckConstraint) -> String {
    if constraint.definition.is_empty() {
        constraint.name.clone()
    } else {
        format!("{} · {}", constraint.name, constraint.definition)
    }
}

#[track_caller]
fn structure_message(message: &str, cx: &Context<QueryWorkbench>) -> AnyElement {
    div()
        .text_color(cx.theme().muted_foreground)
        .child(Label::new(message.to_owned()).text_color(cx.theme().muted_foreground))
        .into_any_element()
}
