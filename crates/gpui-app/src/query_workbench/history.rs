use super::QueryWorkbench;
use crate::app::tokens;
use db_pro_protocol::{UiCommand, UiEvent, UiQueryHistoryEntry, UiQueryHistoryStatus};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::Input,
    label::Label,
    scroll::ScrollableElement as _,
    toolbar::Toolbar,
    ActiveTheme as _, Disableable as _,
};
use gpui_kit::{div, px, Context, IntoElement, ParentElement as _, Styled as _, Window};

const QUERY_HISTORY_LIMIT: u32 = 500;
const QUERY_HISTORY_VISIBLE_LIMIT: usize = 50;

impl QueryWorkbench {
    pub(super) fn on_query_history_event(&mut self, event: &UiEvent) -> bool {
        match event {
            UiEvent::QueryHistoryLoaded { request_id, entries } if self.query_history_request == Some(*request_id) => {
                self.query_history_request = None;
                self.query_history = Some(entries.clone());
                self.query_history_error = None;
                true
            }
            UiEvent::QueryFailed { request_id, message } if self.query_history_request == Some(*request_id) => {
                self.query_history_request = None;
                self.query_history_error = Some(message.clone());
                true
            }
            _ => false,
        }
    }

    pub(super) fn reload_query_history(&mut self) {
        let request_id = self.bridge.next_request_id();
        self.query_history_request = Some(request_id);
        self.query_history_error = None;
        if self
            .bridge
            .send(UiCommand::LoadQueryHistory {
                request_id,
                connection_id: self.connection.id.clone(),
                limit: QUERY_HISTORY_LIMIT,
            })
            .is_err()
        {
            self.query_history_request = None;
            self.query_history_error = Some("Runtime command channel is closed".to_owned());
        }
    }

    fn open_history_entry(&mut self, entry: &UiQueryHistoryEntry, window: &mut Window, cx: &mut Context<Self>) {
        self.active_tab_mut().replace_sql(&entry.sql, window, cx);
        self.query_history_expanded = false;
        self.clear_output();
        let tab = self.active_tab_mut();
        tab.error = None;
        tab.destructive_confirmation = None;
        tab.status = "Loaded query from history".to_owned();
    }

    pub(super) fn render_query_history(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.query_history.as_ref().map_or(0, Vec::len);
        let toggle_label = if self.query_history_expanded {
            format!("Hide history · {count}")
        } else {
            format!("Query history · {count}")
        };
        let header = Toolbar::new("query-history-actions")
            .child(
                Button::new("toggle-query-history")
                    .secondary()
                    .label(toggle_label)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.query_history_expanded = !this.query_history_expanded;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("reload-query-history")
                    .secondary()
                    .label("Reload")
                    .disabled(self.query_history_request.is_some())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.reload_query_history();
                        cx.notify();
                    })),
            );
        let section = div().flex().flex_col().gap_2().w_full().child(header);
        if self.query_history_expanded {
            section.child(self.render_query_history_contents(cx))
        } else {
            section
        }
    }

    fn render_query_history_contents(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut contents = div().flex().flex_col().gap_2();
        contents = contents.child(div().w_full().child(Input::new(&self.query_history_filter)));
        if let Some(error) = &self.query_history_error {
            contents = contents.child(
                div()
                    .text_color(cx.theme().danger)
                    .child(Label::new(error.clone()).text_color(cx.theme().danger)),
            );
        }
        if self.query_history_request.is_some() {
            contents = contents.child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child(Label::new("Loading query history…").text_color(cx.theme().muted_foreground)),
            );
        }
        if let Some(entries) = &self.query_history {
            let filter = self.query_history_filter.read(cx).value().trim().to_lowercase();
            let matches = entries
                .iter()
                .filter(|entry| history_matches(entry, &filter))
                .take(QUERY_HISTORY_VISIBLE_LIMIT)
                .cloned()
                .collect::<Vec<_>>();
            if matches.is_empty() && self.query_history_request.is_none() {
                let message = if entries.is_empty() {
                    "No queries have been recorded for this connection."
                } else {
                    "No history entries match this filter."
                };
                contents = contents.child(
                    div()
                        .text_color(cx.theme().muted_foreground)
                        .child(Label::new(message).text_color(cx.theme().muted_foreground)),
                );
            } else {
                let list = matches
                    .into_iter()
                    .fold(div().flex().flex_col().gap_1(), |list, entry| {
                        list.child(self.render_history_entry(entry, cx))
                    });
                contents = contents.child(div().max_h(px(148.)).overflow_y_scrollbar().child(list));
            }
        }
        contents.into_any_element()
    }

    fn render_history_entry(&self, entry: UiQueryHistoryEntry, cx: &mut Context<Self>) -> impl IntoElement {
        let preview = entry.sql.lines().next().unwrap_or_default().trim();
        let preview = truncate(preview, 88);
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_2()
            .py_1()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w(px(0.))
                    .flex_1()
                    .child(div().text_size(tokens::text_caption()).child(Label::new(preview)))
                    .child(
                        div()
                            .text_size(tokens::text_badge())
                            .text_color(cx.theme().muted_foreground)
                            .child(Label::new(history_detail(&entry)).text_color(cx.theme().muted_foreground)),
                    ),
            )
            .child(self.render_history_actions(entry, cx))
    }

    fn render_history_actions(&self, entry: UiQueryHistoryEntry, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap_1()
            .child(
                Button::new(format!("open-history-{}", entry.id))
                    .secondary()
                    .label("Open")
                    .on_click(cx.listener({
                        let entry = entry.clone();
                        move |this, _, window, cx| {
                            this.open_history_entry(&entry, window, cx);
                            cx.notify();
                        }
                    })),
            )
            .child(
                Button::new(format!("run-history-{}", entry.id))
                    .primary()
                    .label("Run")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_history_entry(&entry, window, cx);
                        this.run(cx);
                        cx.notify();
                    })),
            )
    }
}

fn history_matches(entry: &UiQueryHistoryEntry, filter: &str) -> bool {
    filter.is_empty()
        || entry.sql.to_lowercase().contains(filter)
        || entry
            .error_summary
            .as_deref()
            .unwrap_or_default()
            .to_lowercase()
            .contains(filter)
}

fn status_label(status: UiQueryHistoryStatus) -> &'static str {
    match status {
        UiQueryHistoryStatus::Success => "Success",
        UiQueryHistoryStatus::Failed => "Failed",
        UiQueryHistoryStatus::Cancelled => "Cancelled",
    }
}

fn history_detail(entry: &UiQueryHistoryEntry) -> String {
    format!(
        "{} · {} ms · {} row(s)",
        status_label(entry.status),
        entry.duration_ms,
        entry.row_count.unwrap_or_default()
    )
}

fn truncate(value: &str, max_chars: usize) -> String {
    let mut chars = value.chars();
    let prefix = chars.by_ref().take(max_chars).collect::<String>();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}
