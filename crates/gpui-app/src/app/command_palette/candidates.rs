//! Quick Open & Command Palette candidate collectors, SQL formatters, and scored ranking.

use std::collections::BTreeMap;

use db_pro_core::application::result_export::{qualified_sql_name, quote_sql_identifier};
use db_pro_protocol::UiSchemaSummary;
use gpui_kit::assets::IconName as LucideIcon;

use super::{PaletteAction, PaletteEntry, QuickOpenConnectionCache, QuickOpenKind, QuickOpenScope};
use crate::app::keybindings::{default_keybinding_catalog, resolved_shortcut};
use crate::app::snippets::SNIPPETS;
use crate::app::workspace_section::WorkspaceSection;

pub(super) fn collect_cached_candidates(
    cache: &QuickOpenConnectionCache,
    driver: &str,
    out: &mut Vec<(QuickOpenKind, PaletteEntry)>,
) {
    if let Some(schema) = &cache.schema {
        collect_schema_candidates(schema, driver, out);
    }
    collect_query_and_file_candidates(cache, out);
}

fn collect_schema_candidates(schema: &UiSchemaSummary, driver: &str, out: &mut Vec<(QuickOpenKind, PaletteEntry)>) {
    for table in &schema.table_details {
        let qualified = format!("{}.{}", table.schema, table.name);
        out.push((
            QuickOpenKind::Table,
            PaletteEntry {
                icon: QuickOpenKind::Table.icon(),
                title: table.name.clone(),
                subtitle: format!("Table · {qualified}"),
                preview_detail: format!("Table · {qualified} ({} columns)", table.columns.len()),
                shortcut: None,
                action: PaletteAction::OpenTable {
                    schema: table.schema.clone(),
                    name: table.name.clone(),
                },
            },
        ));
        for col in &table.columns {
            out.push((
                QuickOpenKind::Column,
                PaletteEntry {
                    icon: QuickOpenKind::Column.icon(),
                    title: col.name.clone(),
                    subtitle: format!("Column · {qualified} ({})", col.data_type),
                    preview_detail: format!("Column · {qualified}.{} · {}", col.name, col.data_type),
                    shortcut: None,
                    action: PaletteAction::OpenColumn {
                        schema: table.schema.clone(),
                        table: table.name.clone(),
                        column: col.name.clone(),
                    },
                },
            ));
        }
    }
    collect_routine_and_view_candidates(schema, driver, out);
}

fn collect_routine_and_view_candidates(
    schema: &UiSchemaSummary,
    driver: &str,
    out: &mut Vec<(QuickOpenKind, PaletteEntry)>,
) {
    for view in &schema.views {
        let sql = if view.definition.trim().is_empty() {
            format_open_table_sql(driver, &view.schema, &view.name)
        } else {
            view.definition.clone()
        };
        out.push((
            QuickOpenKind::View,
            PaletteEntry {
                icon: QuickOpenKind::View.icon(),
                title: view.name.clone(),
                subtitle: format!("View · {}.{}", view.schema, view.name),
                preview_detail: format!(
                    "View · {}.{} — {}",
                    view.schema,
                    view.name,
                    collapse_whitespace(&sql, 90)
                ),
                shortcut: None,
                action: PaletteAction::OpenSql(sql),
            },
        ));
    }
    for func in &schema.functions {
        let sql = if func.definition.trim().is_empty() {
            format!("-- Function {}.{}({})", func.schema, func.name, func.identity_arguments)
        } else {
            func.definition.clone()
        };
        let sig = format!("{}.{}({})", func.schema, func.name, func.identity_arguments);
        out.push((
            QuickOpenKind::Function,
            PaletteEntry {
                icon: QuickOpenKind::Function.icon(),
                title: func.name.clone(),
                subtitle: format!("Function · {sig}"),
                preview_detail: format!("Function · {sig}"),
                shortcut: None,
                action: PaletteAction::OpenSql(sql),
            },
        ));
    }
}

fn collect_query_and_file_candidates(cache: &QuickOpenConnectionCache, out: &mut Vec<(QuickOpenKind, PaletteEntry)>) {
    for saved in &cache.saved_queries {
        let folder = saved.folder.as_deref().unwrap_or("Saved Queries");
        out.push((
            QuickOpenKind::SavedQuery,
            PaletteEntry {
                icon: QuickOpenKind::SavedQuery.icon(),
                title: saved.name.clone(),
                subtitle: format!("{folder} · {}", first_line_preview(&saved.sql, 56)),
                preview_detail: collapse_whitespace(&saved.sql, 180),
                shortcut: None,
                action: PaletteAction::OpenSql(saved.sql.clone()),
            },
        ));
    }
    collect_history_and_file_candidates(cache, out);
}

pub(super) fn collect_tab_candidates(tabs: &[(String, String, String)], out: &mut Vec<(QuickOpenKind, PaletteEntry)>) {
    for (id, title, sql) in tabs {
        out.push((
            QuickOpenKind::Tab,
            PaletteEntry {
                icon: QuickOpenKind::Tab.icon(),
                title: title.clone(),
                subtitle: format!("Tab · {}", first_line_preview(sql, 56)),
                preview_detail: collapse_whitespace(sql, 180),
                shortcut: None,
                action: PaletteAction::ActivateTab(id.clone()),
            },
        ));
    }
}

fn collect_history_and_file_candidates(cache: &QuickOpenConnectionCache, out: &mut Vec<(QuickOpenKind, PaletteEntry)>) {
    for entry in cache.history.iter().take(100) {
        let preview = first_line_preview(&entry.sql, 64);
        out.push((
            QuickOpenKind::History,
            PaletteEntry {
                icon: QuickOpenKind::History.icon(),
                title: if preview.is_empty() {
                    "Query history entry".to_owned()
                } else {
                    preview
                },
                subtitle: format!("History · {} ms", entry.duration_ms),
                preview_detail: collapse_whitespace(&entry.sql, 180),
                shortcut: None,
                action: PaletteAction::OpenSql(entry.sql.clone()),
            },
        ));
    }
    for path in &cache.workspace_files {
        out.push((
            QuickOpenKind::WorkspaceFile,
            PaletteEntry {
                icon: QuickOpenKind::WorkspaceFile.icon(),
                title: path.rsplit('/').next().unwrap_or(path).to_owned(),
                subtitle: format!("File · {path}"),
                preview_detail: format!("File · {path}"),
                shortcut: None,
                action: PaletteAction::OpenWorkspaceFile(path.clone()),
            },
        ));
    }
}

pub(super) fn collect_catalog_command_entries(
    overrides: &BTreeMap<String, String>,
    has_workspace: bool,
) -> Vec<PaletteEntry> {
    default_keybinding_catalog()
        .iter()
        .filter(|cmd| {
            (!cmd.workspace_only || has_workspace)
                && !matches!(
                    cmd.id,
                    "palette.quick_open" | "palette.commands" | "palette.quick_open_alt"
                )
        })
        .map(|cmd| PaletteEntry {
            icon: command_icon(cmd.id),
            title: cmd.title.to_owned(),
            subtitle: cmd.id.to_owned(),
            preview_detail: format!("Action · {} ({})", cmd.title, cmd.id),
            shortcut: Some(resolved_shortcut(overrides, cmd.id)),
            action: command_action_for_id(cmd.id),
        })
        .collect()
}

pub(super) fn append_workspace_command_entries(entries: &mut Vec<PaletteEntry>) {
    for (name, sql) in SNIPPETS {
        entries.push(PaletteEntry {
            icon: LucideIcon::FileCode,
            title: format!("Snippet: {name}"),
            subtitle: "Insert SQL snippet with tab stops".to_owned(),
            preview_detail: format!("Snippet · {}", collapse_whitespace(sql, 120)),
            shortcut: None,
            action: PaletteAction::Snippet(sql),
        });
    }
    for section in WorkspaceSection::ALL {
        entries.push(PaletteEntry {
            icon: LucideIcon::Compass,
            title: format!("Go to {}", section.localized_label()),
            subtitle: "Switch workspace view".to_owned(),
            preview_detail: format!("Workspace Section · {}", section.localized_label()),
            shortcut: None,
            action: PaletteAction::Section(section),
        });
    }
}

pub(in crate::app) fn format_open_table_sql(driver: &str, schema: &str, name: &str) -> String {
    let target = qualified_sql_name(driver, schema, name);
    format!("SELECT * FROM {target} LIMIT 100;")
}

pub(in crate::app) fn format_open_column_sql(driver: &str, schema: &str, table: &str, column: &str) -> String {
    let target = qualified_sql_name(driver, schema, table);
    let col = quote_sql_identifier(driver, column);
    format!("SELECT {col} FROM {target} LIMIT 100;")
}

pub(crate) fn score_quick_open(query: &str, title: &str, subtitle: &str, kind: QuickOpenKind) -> Option<u32> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Some(1_000 + kind.rank_boost());
    }
    let title_l = title.to_ascii_lowercase();
    let subtitle_l = subtitle.to_ascii_lowercase();
    let base_score = if title_l == q {
        50_000 + kind.exact_match_boost()
    } else if title_l.starts_with(&q) {
        40_000 + kind.rank_boost()
    } else if let Some(title_score) = score_title_match(&q, &title_l) {
        title_score + kind.rank_boost()
    } else if subtitle_l.contains(&q) {
        20_000 + kind.rank_boost()
    } else {
        let fuzzy = fuzzy_subsequence_score(&q, &subtitle_l)?;
        12_000 + kind.rank_boost() + fuzzy
    };
    let brevity = 1_000u32.saturating_sub(title.len() as u32);
    Some(base_score + brevity)
}

fn score_title_match(needle: &str, title_l: &str) -> Option<u32> {
    let substr = title_l.contains(needle).then_some(30_000u32);
    let fuzzy = fuzzy_subsequence_score(needle, title_l).map(|score| 24_000 + score);
    match (substr, fuzzy) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

pub(super) fn title_match_ranges(query: &str, title: &str) -> Vec<std::ops::Range<usize>> {
    // ASCII folding preserves the original title's UTF-8 byte offsets.
    let needle = query.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    let title = title.to_ascii_lowercase();
    if let Some(start) = title.find(&needle) {
        let range = start..start + needle.len();
        return Vec::from([range]);
    }

    let ranges: Vec<_> = subsequence_matches(&needle, &title).collect();
    if ranges.len() == needle.chars().count() {
        ranges
    } else {
        Vec::new()
    }
}

fn subsequence_matches<'a>(needle: &'a str, haystack: &'a str) -> impl Iterator<Item = std::ops::Range<usize>> + 'a {
    haystack
        .char_indices()
        .scan(needle.chars().peekable(), |remaining, (start, ch)| {
            let expected = *remaining.peek()?;
            Some((ch == expected).then(|| {
                remaining.next();
                start..start + ch.len_utf8()
            }))
        })
        .flatten()
}

/// Scores an ordered subsequence match (e.g. `"oi"` -> `"order_items"`, `"cid"` -> `"customer_id"`).
/// Rewards word-boundary starts (`_`, `.`, `-`, `/`, space), all-boundary acronyms, and consecutive runs.
pub(crate) fn fuzzy_subsequence_score(needle: &str, haystack: &str) -> Option<u32> {
    let mut score = 0;
    let mut count = 0;
    let mut boundary_hits = 0;
    let mut prev_end = None;

    for range in subsequence_matches(needle, haystack) {
        let is_boundary =
            range.start == 0 || matches!(haystack.as_bytes()[range.start - 1], b'_' | b'.' | b'-' | b'/' | b' ');
        if is_boundary {
            boundary_hits += 1;
            score += 40;
        }
        score += if prev_end == Some(range.start) { 25 } else { 5 };
        prev_end = Some(range.end);
        count += 1;
    }
    if count != needle.chars().count() {
        return None;
    }
    if boundary_hits == count && count >= 2 {
        score += 8_000;
    }
    Some(score)
}

pub(super) fn rank_command_entries(entries: Vec<PaletteEntry>, query: &str) -> Vec<PaletteEntry> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return entries;
    }
    let mut scored: Vec<(u32, usize, PaletteEntry)> = entries
        .into_iter()
        .enumerate()
        .filter_map(|(idx, entry)| {
            let title_l = entry.title.to_ascii_lowercase();
            let sub_l = entry.subtitle.to_ascii_lowercase();
            let score = if title_l == q {
                50_000
            } else if title_l.starts_with(&q) {
                40_000
            } else if title_l.contains(&q) {
                30_000
            } else if let Some(fuzzy) = fuzzy_subsequence_score(&q, &title_l) {
                24_000 + fuzzy
            } else if sub_l.contains(&q) {
                18_000
            } else {
                return None;
            };
            Some((score, idx, entry))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, _, entry)| entry).collect()
}

pub(in crate::app) fn rank_quick_open_candidates(
    entries: &[(QuickOpenKind, PaletteEntry)],
    query: &str,
    scope: QuickOpenScope,
    limit: usize,
) -> Vec<PaletteEntry> {
    let q = query.trim().to_ascii_lowercase();
    let mut scored: Vec<(u32, &PaletteEntry)> = entries
        .iter()
        .filter(|(kind, _)| kind.matches_scope(scope))
        .filter_map(|(kind, entry)| {
            score_quick_open(query, &entry.title, &entry.subtitle, *kind)
                .or_else(|| {
                    (!q.is_empty() && entry.preview_detail.to_ascii_lowercase().contains(&q))
                        .then_some(15_000 + kind.rank_boost())
                })
                .map(|score| (score, entry))
        })
        .collect();
    scored.sort_by(|(a_score, a_item), (b_score, b_item)| {
        b_score
            .cmp(a_score)
            .then_with(|| {
                a_item
                    .title
                    .to_ascii_lowercase()
                    .cmp(&b_item.title.to_ascii_lowercase())
            })
            .then_with(|| {
                a_item
                    .subtitle
                    .to_ascii_lowercase()
                    .cmp(&b_item.subtitle.to_ascii_lowercase())
            })
    });
    scored.into_iter().take(limit).map(|(_, entry)| entry.clone()).collect()
}

pub(super) fn first_line_preview(sql: &str, max_chars: usize) -> String {
    let line = sql.lines().find(|line| !line.trim().is_empty()).unwrap_or("").trim();
    truncate_chars(line, max_chars)
}

pub(super) fn collapse_whitespace(text: &str, max_chars: usize) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    truncate_chars(&collapsed, max_chars)
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let prefix: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}

fn command_icon(command_id: &str) -> LucideIcon {
    match command_id {
        "view.toggle_sidebar" => LucideIcon::PanelLeft,
        "view.toggle_services" => LucideIcon::Terminal,
        "view.zoom_in" => LucideIcon::Plus,
        "view.zoom_out" => LucideIcon::Minus,
        "view.zoom_reset" => LucideIcon::RotateCcw,
        "editor.find" => LucideIcon::Search,
        "query.save" | "query.save_as" => LucideIcon::Save,
        "query.run" | "query.run_all" => LucideIcon::Play,
        "query.format" => LucideIcon::Sparkles,
        "connection.new" => LucideIcon::Plug,
        "query.new" => LucideIcon::Plus,
        "query.close" => LucideIcon::X,
        "query.reopen" => LucideIcon::RotateCcw,
        "table.open" => LucideIcon::Table,
        "result.focus" => LucideIcon::Rows3,
        "editor.comment" => LucideIcon::MessageSquareCode,
        "editor.block_comment" => LucideIcon::MessageSquareCode,
        "editor.duplicate" | "editor.duplicate_alt" => LucideIcon::Copy,
        "editor.move_line_up" => LucideIcon::ArrowUp,
        "editor.move_line_down" => LucideIcon::ArrowDown,
        "editor.go_to_line" => LucideIcon::ListOrdered,
        "editor.uppercase" | "editor.lowercase" => LucideIcon::CaseSensitive,
        "settings.open" => LucideIcon::Settings,
        id if id.starts_with("section.") => LucideIcon::Compass,
        _ => LucideIcon::Command,
    }
}

fn command_action_for_id(command_id: &str) -> PaletteAction {
    match command_id {
        "view.toggle_sidebar" => PaletteAction::ToggleSidebar,
        "view.toggle_services" => PaletteAction::ToggleServices,
        "view.zoom_in" => PaletteAction::ZoomIn,
        "view.zoom_out" => PaletteAction::ZoomOut,
        "view.zoom_reset" => PaletteAction::ZoomReset,
        "editor.find" => PaletteAction::FindInEditor,
        "query.save" => PaletteAction::SaveQuery,
        "query.save_as" => PaletteAction::SaveQueryAs,
        "query.run" => PaletteAction::RunQuery,
        "query.run_all" => PaletteAction::RunScript,
        "query.format" => PaletteAction::FormatQuery,
        "connection.new" => PaletteAction::NewConnection,
        "query.new" => PaletteAction::NewQuery,
        "query.close" => PaletteAction::CloseQuery,
        "query.reopen" => PaletteAction::ReopenQuery,
        "table.open" => PaletteAction::OpenTablePrompt,
        "result.focus" => PaletteAction::FocusResults,
        "editor.comment" => PaletteAction::ToggleComment,
        "editor.block_comment" => PaletteAction::ToggleBlockComment,
        "editor.duplicate" | "editor.duplicate_alt" => PaletteAction::Duplicate,
        "editor.move_line_up" => PaletteAction::MoveLineUp,
        "editor.move_line_down" => PaletteAction::MoveLineDown,
        "editor.go_to_line" => PaletteAction::GoToLine,
        "editor.uppercase" => PaletteAction::Uppercase,
        "editor.lowercase" => PaletteAction::Lowercase,
        "settings.open" => PaletteAction::OpenSettings,
        "section.query" => PaletteAction::Section(WorkspaceSection::Query),
        "section.builder" => PaletteAction::Section(WorkspaceSection::Builder),
        "section.compare" => PaletteAction::Section(WorkspaceSection::Compare),
        "section.snapshots" => PaletteAction::Section(WorkspaceSection::Snapshots),
        "section.data" => PaletteAction::Section(WorkspaceSection::Data),
        "section.files" => PaletteAction::Section(WorkspaceSection::Files),
        "section.agent" => PaletteAction::Section(WorkspaceSection::Agent),
        "section.tasks" => PaletteAction::Section(WorkspaceSection::Tasks),
        _ => PaletteAction::ToggleTheme,
    }
}

#[cfg(test)]
#[path = "tests/candidates_tests.rs"]
mod tests;
