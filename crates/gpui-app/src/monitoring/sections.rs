use crate::app::tokens;
use crate::ui::keyed_label;
use crate::ui::scoped;
use db_pro_core::domain::monitoring::MonitoringSnapshot;
use gpui_kit::component::{label::Label, ActiveTheme as _};
use gpui_kit::{div, AnyElement, Context, IntoElement, ParentElement as _, Styled as _};

use super::filters::{blocking_chains, BlockingChain};
use super::MonitoringPanel;

pub(super) fn render_server(snapshot: &MonitoringSnapshot, cx: &Context<MonitoringPanel>) -> AnyElement {
    let mut section = section("Server".to_owned());
    if !snapshot.message.is_empty() {
        section = section.child(muted(snapshot.message.clone(), cx));
    }
    if let Some(server) = &snapshot.server {
        section = section.child(Label::new(format!(
            "{} · {} · connections {} / {} · size {}",
            or_dash(&server.version),
            or_dash(&server.current_database),
            number(server.current_connections),
            number(server.max_connections),
            server.database_size_bytes.map(bytes).unwrap_or_else(|| "—".to_owned()),
        )));
    }
    if let Some(local) = &snapshot.local {
        section = section
            .child(Label::new(format!(
                "Journal {} · pages {} × {} B · free pages {} · file {}",
                or_dash(&local.journal_mode),
                number(local.page_count),
                number(local.page_size),
                number(local.freelist_count),
                local.file_size_bytes.map(bytes).unwrap_or_else(|| "—".to_owned()),
            )))
            .child(muted(local.note.clone(), cx));
    }
    section.into_any_element()
}

pub(super) fn render_locks(snapshot: &MonitoringSnapshot, cx: &Context<MonitoringPanel>) -> AnyElement {
    let section = section(format!("Locks · {}", snapshot.locks.len()));
    if let Some(error) = &snapshot.lock_error {
        return section
            .child(
                div()
                    .text_color(cx.theme().danger)
                    .child(Label::new(error.clone()).text_color(cx.theme().danger)),
            )
            .into_any_element();
    }
    if snapshot.locks.is_empty() {
        return section
            .child(muted("No locks reported.".to_owned(), cx))
            .into_any_element();
    }
    section
        .children(snapshot.locks.iter().enumerate().map(|(index, lock)| {
            Label::new(format!(
                "PID {} · {} · {} · {}{}",
                lock.locked_pid,
                or_dash(&lock.relation),
                or_dash(&lock.mode),
                if lock.granted { "granted" } else { "waiting" },
                lock.blocker_pid
                    .map(|pid| format!(" · blocked by {pid}"))
                    .unwrap_or_default(),
            ))
            .id(("monitoring-lock", index))
        }))
        .into_any_element()
}

/// "Blocking Lock Chain" (Stitch screen 68): walks each waiting lock up through
/// every backend it is transitively blocked by, to the one holding it outright.
pub(super) fn render_blocking_chains(snapshot: &MonitoringSnapshot, cx: &Context<MonitoringPanel>) -> AnyElement {
    let chains = blocking_chains(snapshot);
    let section = section(format!("Blocking chains · {}", chains.len()));
    if chains.is_empty() {
        return section
            .child(muted("No session is currently waiting on a lock.".to_owned(), cx))
            .into_any_element();
    }
    section
        .children(
            chains
                .iter()
                .enumerate()
                .map(|(index, chain)| scoped(("blocking-chain", index), render_blocking_chain(chain, cx))),
        )
        .into_any_element()
}

fn render_blocking_chain(chain: &BlockingChain<'_>, _cx: &Context<MonitoringPanel>) -> AnyElement {
    let mut parts = Vec::new();
    for link in &chain.links {
        let waiter = match link.waiter {
            Some(session) => format!(
                "PID {} ({} · {})",
                link.lock.locked_pid,
                or_dash(&session.username),
                session.state.as_deref().unwrap_or("—"),
            ),
            None => format!("PID {}", link.lock.locked_pid),
        };
        parts.push(format!(
            "{waiter} waiting {} on {}",
            or_dash(&link.lock.mode),
            or_dash(&link.lock.relation),
        ));
    }
    if let Some(root) = chain.root_blocker_id {
        parts.push(format!("blocked by PID {root}"));
    }
    Label::new(parts.join(" → ")).into_any_element()
}

pub(super) fn render_relations(snapshot: &MonitoringSnapshot, cx: &Context<MonitoringPanel>) -> AnyElement {
    let section = section(format!("Relation sizes · {}", snapshot.relation_sizes.len()));
    if snapshot.relation_sizes.is_empty() {
        return section
            .child(muted("No relation size data.".to_owned(), cx))
            .into_any_element();
    }
    section
        .children(snapshot.relation_sizes.iter().map(|relation| {
            keyed_label(format!(
                "{}.{} · {} · total {} · table {} · indexes {}",
                relation.schema,
                relation.name,
                relation.kind,
                bytes(relation.total_bytes),
                bytes(relation.table_bytes),
                bytes(relation.index_bytes),
            ))
        }))
        .into_any_element()
}

#[track_caller]
pub(super) fn section(title: String) -> gpui_kit::Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(div().text_size(tokens::text_body()).child(Label::new(title)))
}

#[track_caller]
pub(super) fn muted(text: String, cx: &Context<MonitoringPanel>) -> AnyElement {
    div()
        .text_size(tokens::text_caption())
        .text_color(cx.theme().muted_foreground)
        .child(Label::new(text).text_color(cx.theme().muted_foreground))
        .into_any_element()
}

pub(super) fn or_dash(value: &Option<String>) -> &str {
    value.as_deref().unwrap_or("—")
}

fn number(value: Option<u64>) -> String {
    value.map(|value| value.to_string()).unwrap_or_else(|| "—".to_owned())
}

fn bytes(value: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut size = value as f64;
    let mut unit = 0;
    while size >= 1024. && unit < UNITS.len() - 1 {
        size /= 1024.;
        unit += 1;
    }
    if unit == 0 {
        format!("{value} B")
    } else {
        format!("{size:.1} {}", UNITS[unit])
    }
}
