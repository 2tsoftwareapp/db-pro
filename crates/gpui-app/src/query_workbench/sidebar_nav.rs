//! Keyboard cursor and tree navigation for the schema explorer.

use super::sidebar_model::{is_open_row, SidebarRow, TableSectionKind};
use super::sidebar_objects::ObjectKind;

/// The explorer row the keyboard cursor sits on. It survives re-filtering; objects known only by
/// their position do not survive a reload, see [`SidebarCursor::survives_reload`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum SidebarCursor {
    Schema(String),
    ObjectGroup {
        schema: String,
        kind: ObjectKind,
    },
    ObjectItem {
        kind: ObjectKind,
        index: usize,
    },
    Table(String),
    Column {
        table_id: String,
        column_index: usize,
    },
    TableSection {
        table_id: String,
        section: TableSectionKind,
    },
    Index {
        table_id: String,
        index_pos: usize,
    },
    ForeignKey {
        table_id: String,
        fk_index: usize,
    },
    Trigger {
        table_id: String,
        trigger_index: usize,
    },
}

impl SidebarCursor {
    pub(super) fn of(row: &SidebarRow) -> Self {
        match row.clone() {
            SidebarRow::Schema { name } => Self::Schema(name),
            SidebarRow::ObjectGroup { schema, kind, .. } => Self::ObjectGroup { schema, kind },
            SidebarRow::ObjectItem { kind, index } => Self::ObjectItem { kind, index },
            SidebarRow::Table { id, .. } => Self::Table(id),
            SidebarRow::Column {
                table_id, column_index, ..
            } => Self::Column { table_id, column_index },
            SidebarRow::TableSection { table_id, section, .. } => Self::TableSection { table_id, section },
            SidebarRow::Index { table_id, index_pos } => Self::Index { table_id, index_pos },
            SidebarRow::ForeignKey { table_id, fk_index, .. } => Self::ForeignKey { table_id, fk_index },
            SidebarRow::Trigger {
                table_id,
                trigger_index,
            } => Self::Trigger {
                table_id,
                trigger_index,
            },
        }
    }

    /// Whether the cursor still means the same object once the schema was read again. A position
    /// may then belong to the next object, which a shortcut such as Delete must never hit.
    pub(super) fn survives_reload(&self) -> bool {
        matches!(
            self,
            Self::Schema(_) | Self::ObjectGroup { .. } | Self::Table(_) | Self::TableSection { .. }
        )
    }

    /// Rows that open and close. Everything else is acted on.
    fn is_container(&self) -> bool {
        matches!(
            self,
            Self::Schema(_) | Self::ObjectGroup { .. } | Self::TableSection { .. }
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SidebarKey {
    Up,
    Down,
    Left,
    Right,
    Enter,
}

impl SidebarKey {
    pub(super) fn from_keystroke(key: &str) -> Option<Self> {
        match key {
            "up" => Some(Self::Up),
            "down" => Some(Self::Down),
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            "enter" => Some(Self::Enter),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum SidebarKeyEffect {
    /// Put the cursor on this row; the index is its position in the visible rows.
    Move(SidebarCursor, usize),
    Toggle(SidebarCursor),
    Activate(SidebarCursor),
    None,
}

/// Tree navigation: Up/Down walk the visible rows, Right opens a row then enters it, Left closes
/// a row or climbs to its parent, Enter toggles a folder or acts on an object.
///
/// While a search is active (`filtering`) every match stays open, so Left only climbs.
pub(super) fn sidebar_key_effect(
    rows: &[SidebarRow],
    filtering: bool,
    cursor: Option<&SidebarCursor>,
    key: SidebarKey,
) -> SidebarKeyEffect {
    let Some(position) = cursor.and_then(|c| rows.iter().position(|row| SidebarCursor::of(row) == *c)) else {
        return match key {
            SidebarKey::Up | SidebarKey::Down if !rows.is_empty() => move_to(rows, 0),
            _ => SidebarKeyEffect::None,
        };
    };
    let current = SidebarCursor::of(&rows[position]);
    let expandable = current.is_container() || matches!(current, SidebarCursor::Table(_));
    let open = is_open_row(rows, position);
    match key {
        SidebarKey::Down if position + 1 < rows.len() => move_to(rows, position + 1),
        SidebarKey::Up if position > 0 => move_to(rows, position - 1),
        SidebarKey::Right if open => move_to(rows, position + 1),
        SidebarKey::Right if expandable => SidebarKeyEffect::Toggle(current),
        SidebarKey::Left if open && !filtering => SidebarKeyEffect::Toggle(current),
        SidebarKey::Left => {
            parent_position(rows, position).map_or(SidebarKeyEffect::None, |index| move_to(rows, index))
        }
        SidebarKey::Enter if current.is_container() => SidebarKeyEffect::Toggle(current),
        SidebarKey::Enter => SidebarKeyEffect::Activate(current),
        _ => SidebarKeyEffect::None,
    }
}

fn move_to(rows: &[SidebarRow], index: usize) -> SidebarKeyEffect {
    SidebarKeyEffect::Move(SidebarCursor::of(&rows[index]), index)
}

fn parent_position(rows: &[SidebarRow], position: usize) -> Option<usize> {
    let depth = rows[position].depth();
    rows[..position].iter().rposition(|row| row.depth() < depth)
}

#[cfg(test)]
#[path = "tests/sidebar_nav_tests.rs"]
mod tests;
