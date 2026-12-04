//! Reads a CSV file into the import box; preview and confirmation stay unchanged.

use gpui_kit::{Context, Window};

use super::DataToolsPanel;

/// Far above the 500-row import cap, small enough to keep the text box responsive.
const MAX_CSV_BYTES: usize = 1024 * 1024;

fn decode_csv(bytes: Vec<u8>) -> Result<String, String> {
    if bytes.len() > MAX_CSV_BYTES {
        return Err("The CSV file is larger than 1 MiB.".to_owned());
    }
    let text = String::from_utf8(bytes).map_err(|_| "The CSV file is not valid UTF-8.".to_owned())?;
    // A byte-order mark would become part of the first column name.
    Ok(text.strip_prefix('\u{feff}').map(str::to_owned).unwrap_or(text))
}

impl DataToolsPanel {
    pub(super) fn load_csv_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let dialog = rfd::AsyncFileDialog::new()
                .set_title("Load CSV")
                .add_filter("CSV", &["csv"]);
            let Some(file) = dialog.pick_file().await else {
                return;
            };
            let content = decode_csv(file.read().await);
            let _ = this.update_in(cx, |this, window, cx| {
                match (content, &this.import_csv) {
                    (Ok(text), Some(input)) => {
                        input.update(cx, |input, cx| input.set_value(text, window, cx));
                        // A preview of the previous text must not stay applicable.
                        this.import_preview = None;
                        this.import_error = None;
                    }
                    (Err(error), _) => this.import_error = Some(error),
                    (Ok(_), None) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
#[path = "tests/file_load_tests.rs"]
mod tests;
