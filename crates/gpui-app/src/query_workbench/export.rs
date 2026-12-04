//! CSV export of the rows currently loaded in the result grid.

use db_pro_core::application::delimited_transfer::guard_csv_field;
use db_pro_protocol::{UiCell, UiQueryResult};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::{AnyElement, Context, IntoElement as _};

use super::QueryWorkbench;

/// RFC 4180 with the shared spreadsheet formula guard; NULL becomes an empty field.
fn csv_field(value: &str, delimiter: char) -> String {
    let guarded = guard_csv_field(value);
    if guarded.contains([delimiter, '"', '\n', '\r']) {
        format!("\"{}\"", guarded.replace('"', "\"\""))
    } else {
        guarded.into_owned()
    }
}

pub(crate) fn delimited(result: &UiQueryResult, delimiter: char) -> String {
    let separator = delimiter.to_string();
    let header = result.columns.iter().map(|column| csv_field(&column.name, delimiter));
    let mut output = header.collect::<Vec<_>>().join(&separator);
    output.push_str("\r\n");
    for row in &result.rows {
        let fields = row.iter().map(|cell| match cell {
            UiCell::Null => String::new(),
            UiCell::Boolean(value) => value.to_string(),
            UiCell::Number(value) | UiCell::Text(value) | UiCell::Json(value) | UiCell::Bytes(value) => {
                csv_field(value, delimiter)
            }
        });
        output.push_str(&fields.collect::<Vec<_>>().join(&separator));
        output.push_str("\r\n");
    }
    output
}

impl QueryWorkbench {
    fn export_selected_result(&mut self, cx: &mut Context<Self>) {
        let tab = self.active_tab();
        let Some(content) = tab
            .output
            .as_ref()
            .and_then(|output| output.statements.get(tab.selected_statement))
            .and_then(|statement| statement.result_set.as_ref())
            .map(|result| delimited(result, ','))
        else {
            return;
        };
        let tab_id = tab.id.clone();
        cx.spawn(async move |this, cx| {
            let dialog = rfd::AsyncFileDialog::new()
                .set_title("Export loaded rows")
                .add_filter("CSV", &["csv"])
                .set_file_name("result.csv");
            let Some(file) = dialog.save_file().await else {
                return;
            };
            let written = file.write(content.as_bytes()).await;
            let _ = this.update(cx, |this, cx| {
                let Some(index) = this.tab_index(&tab_id) else {
                    return;
                };
                let tab = &mut this.tabs[index];
                match written {
                    Ok(()) => tab.status = format!("Exported {}", file.file_name()),
                    Err(error) => tab.error = Some(format!("Could not export: {error}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn render_export_action(&self, cx: &mut Context<Self>) -> AnyElement {
        Button::new("export-result-csv")
            .ghost()
            .label("Export CSV")
            .on_click(cx.listener(|this, _, _, cx| this.export_selected_result(cx)))
            .into_any_element()
    }
}
