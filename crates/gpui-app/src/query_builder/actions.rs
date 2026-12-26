use super::catalog::{self, CatalogChoice};
use super::inputs::InputField;
use super::model::{
    normalize_aggregate, normalize_operator, split_alias_column, BuilderColumn, BuilderJoin, BuilderOrder,
    BuilderPredicate, BuilderTable,
};
use super::QueryBuilderPanel;
use gpui_kit::Context;

impl QueryBuilderPanel {
    pub(super) fn add_from(&mut self, cx: &mut Context<Self>) {
        let Some(choice) = catalog::selected_choice(&self.catalog, &self.schema_selector, cx) else {
            self.builder_error = Some("Select a table or view first.".to_owned());
            cx.notify();
            return;
        };
        if self.draft.table.is_some() {
            self.builder_error = Some("This builder supports one FROM source. Add other sources with JOIN.".to_owned());
            cx.notify();
            return;
        }
        let alias = self.draft.next_alias(&choice.name);
        self.draft.table = Some(BuilderTable {
            schema: choice.schema,
            name: choice.name,
            alias,
        });
        self.refresh_preview();
        cx.notify();
    }

    pub(super) fn add_join(&mut self, cx: &mut Context<Self>) {
        if self.draft.table.is_none() {
            self.builder_error = Some("Add a FROM table before adding a JOIN.".to_owned());
            cx.notify();
            return;
        }
        let Some(choice) = catalog::selected_choice(&self.catalog, &self.schema_selector, cx) else {
            self.builder_error = Some("Select a table or view to join.".to_owned());
            cx.notify();
            return;
        };
        let Some((left_alias, left_column)) = split_alias_column(&self.inputs.value(InputField::JoinLeft, cx)) else {
            self.builder_error = Some("Join left must be alias.column.".to_owned());
            cx.notify();
            return;
        };
        let Some((right_alias, right_column)) = split_alias_column(&self.inputs.value(InputField::JoinRight, cx))
        else {
            self.builder_error = Some("Join right must be alias.column.".to_owned());
            cx.notify();
            return;
        };
        if self.alias_exists(&right_alias) {
            self.builder_error = Some(format!("Join alias {right_alias} is already in use."));
            cx.notify();
            return;
        }
        if !self.alias_exists(&left_alias) {
            self.builder_error = Some(format!("Join left alias {left_alias} is not in this draft."));
            cx.notify();
            return;
        }
        self.insert_join(choice, left_alias, left_column, right_alias, right_column);
        self.refresh_preview();
        cx.notify();
    }

    pub(super) fn add_fk_join(&mut self, cx: &mut Context<Self>) {
        let Some(primary) = self.draft.table.clone() else {
            self.builder_error = Some("Add a FROM table before using the foreign-key hint.".to_owned());
            cx.notify();
            return;
        };
        let Some(table) = self.schema.as_ref().and_then(|schema| {
            schema.table_details.iter().find(|table| {
                table.name == primary.name && (primary.schema.is_empty() || table.schema == primary.schema)
            })
        }) else {
            self.builder_error = Some("Foreign-key metadata for the FROM table is unavailable.".to_owned());
            cx.notify();
            return;
        };
        let Some(foreign_key) = table.foreign_keys.first() else {
            self.builder_error = Some("No foreign key was found on the FROM table.".to_owned());
            cx.notify();
            return;
        };
        if foreign_key.from_columns.len() != 1 || foreign_key.to_columns.len() != 1 {
            self.builder_error =
                Some("This hint supports single-column foreign keys; add a composite join manually.".to_owned());
            cx.notify();
            return;
        }
        let choice = CatalogChoice {
            label: format!("Table: {}.{}", foreign_key.to_schema, foreign_key.to_table),
            schema: foreign_key.to_schema.clone(),
            name: foreign_key.to_table.clone(),
        };
        let alias = self.draft.next_alias(&choice.name);
        self.draft.joins.push(BuilderJoin {
            table: BuilderTable {
                schema: choice.schema,
                name: choice.name,
                alias: alias.clone(),
            },
            left_alias: primary.alias,
            left_column: foreign_key.from_columns[0].clone(),
            right_alias: alias,
            right_column: foreign_key.to_columns[0].clone(),
        });
        self.refresh_preview();
        cx.notify();
    }

    pub(super) fn add_column(&mut self, cx: &mut Context<Self>) {
        let Some((table_alias, column)) = split_alias_column(&self.inputs.value(InputField::Column, cx)) else {
            self.builder_error = Some("Column must be alias.column.".to_owned());
            cx.notify();
            return;
        };
        if !self.alias_exists(&table_alias) {
            self.builder_error = Some(format!("Column alias {table_alias} is not in this draft."));
            cx.notify();
            return;
        }
        let alias = non_empty(self.inputs.value(InputField::ColumnAlias, cx));
        let aggregate = match normalize_aggregate(&self.inputs.value(InputField::Aggregate, cx)) {
            Ok(aggregate) => aggregate,
            Err(error) => {
                self.builder_error = Some(error);
                cx.notify();
                return;
            }
        };
        self.draft.columns.push(BuilderColumn {
            table_alias,
            column,
            alias,
            aggregate,
        });
        self.draft.select_star = false;
        self.refresh_preview();
        cx.notify();
    }

    /// Ticks or unticks a plain `alias.column` on its table card. A column
    /// added with an alias or aggregate through the manual form is left
    /// alone — only the matching plain selection is toggled.
    pub(super) fn toggle_column_tick(&mut self, table_alias: String, column: String, cx: &mut Context<Self>) {
        let existing = self.draft.columns.iter().position(|selected| {
            selected.table_alias == table_alias
                && selected.column == column
                && selected.aggregate.is_none()
                && selected.alias.is_none()
        });
        match existing {
            Some(index) => {
                self.draft.columns.remove(index);
            }
            None => {
                self.draft.columns.push(BuilderColumn {
                    table_alias,
                    column,
                    alias: None,
                    aggregate: None,
                });
                self.draft.select_star = false;
            }
        }
        self.refresh_preview();
        cx.notify();
    }

    /// Moves a selected column one slot earlier (`delta = -1`) or later
    /// (`delta = 1`) in the SELECT list; out-of-range moves are ignored.
    pub(super) fn move_column(&mut self, index: usize, delta: isize, cx: &mut Context<Self>) {
        let Some(target) = index.checked_add_signed(delta) else {
            return;
        };
        if target >= self.draft.columns.len() {
            return;
        }
        self.draft.columns.swap(index, target);
        self.refresh_preview();
        cx.notify();
    }

    pub(super) fn toggle_predicate_combinator(&mut self, cx: &mut Context<Self>) {
        self.draft.predicate_combinator = self.draft.predicate_combinator.toggled();
        self.refresh_preview();
        cx.notify();
    }

    pub(super) fn add_filter(&mut self, cx: &mut Context<Self>) {
        let Some((left_alias, left_column)) = split_alias_column(&self.inputs.value(InputField::FilterLeft, cx)) else {
            self.builder_error = Some("Filter column must be alias.column.".to_owned());
            cx.notify();
            return;
        };
        if !self.alias_exists(&left_alias) {
            self.builder_error = Some(format!("Filter alias {left_alias} is not in this draft."));
            cx.notify();
            return;
        }
        let typed_op = self.inputs.value(InputField::FilterOperator, cx);
        let typed_op = if typed_op.trim().is_empty() {
            "=".to_owned()
        } else {
            typed_op
        };
        let (op, is_null_check) = match normalize_operator(&typed_op) {
            Ok(operator) => operator,
            Err(error) => {
                self.builder_error = Some(error);
                cx.notify();
                return;
            }
        };
        self.draft.predicates.push(BuilderPredicate {
            left_alias,
            left_column,
            op,
            value: self.inputs.value(InputField::FilterValue, cx),
            is_null_check,
        });
        self.refresh_preview();
        cx.notify();
    }

    pub(super) fn add_order(&mut self, descending: bool, cx: &mut Context<Self>) {
        let Some((alias, column)) = split_alias_column(&self.inputs.value(InputField::OrderBy, cx)) else {
            self.builder_error = Some("ORDER BY must be alias.column.".to_owned());
            cx.notify();
            return;
        };
        if !self.alias_exists(&alias) {
            self.builder_error = Some(format!("ORDER BY alias {alias} is not in this draft."));
            cx.notify();
            return;
        }
        self.draft.order_by.push(BuilderOrder {
            alias,
            column,
            descending,
        });
        self.refresh_preview();
        cx.notify();
    }

    pub(super) fn apply_limit_offset(&mut self, cx: &mut Context<Self>) {
        let limit = parse_optional_number(&self.inputs.value(InputField::Limit, cx), "LIMIT");
        let offset = parse_optional_number(&self.inputs.value(InputField::Offset, cx), "OFFSET");
        let (limit, offset) = match (limit, offset) {
            (Ok(limit), Ok(offset)) => (limit, offset),
            (Err(error), _) | (_, Err(error)) => {
                self.builder_error = Some(error);
                cx.notify();
                return;
            }
        };
        if offset.is_some() && limit.is_none() {
            self.builder_error = Some("Add a LIMIT when using OFFSET.".to_owned());
            cx.notify();
            return;
        }
        self.draft.limit = limit;
        self.draft.offset = offset;
        self.refresh_preview();
        cx.notify();
    }

    pub(super) fn toggle_select_star(&mut self, cx: &mut Context<Self>) {
        self.draft.select_star = !self.draft.select_star;
        self.refresh_preview();
        cx.notify();
    }

    pub(super) fn use_generated_sql(&mut self, cx: &mut Context<Self>) {
        if !self.sql_preview.is_empty() {
            self.pending_sql = Some(self.sql_preview.clone());
            self.notice = Some("Generated SQL is ready for the query editor.".to_owned());
        }
        cx.notify();
    }

    fn insert_join(
        &mut self,
        choice: CatalogChoice,
        left_alias: String,
        left_column: String,
        right_alias: String,
        right_column: String,
    ) {
        self.draft.joins.push(BuilderJoin {
            table: BuilderTable {
                schema: choice.schema,
                name: choice.name,
                alias: right_alias.clone(),
            },
            left_alias,
            left_column,
            right_alias,
            right_column,
        });
    }

    fn alias_exists(&self, alias: &str) -> bool {
        self.draft.table.as_ref().is_some_and(|table| table.alias == alias)
            || self.draft.joins.iter().any(|join| join.table.alias == alias)
    }

    pub(super) fn remove_join_and_dependents(&mut self, index: usize) {
        if index >= self.draft.joins.len() {
            return;
        }
        let mut removed_aliases = vec![self.draft.joins.remove(index).table.alias];
        loop {
            let previous_len = self.draft.joins.len();
            self.draft.joins.retain(|join| {
                if removed_aliases.contains(&join.left_alias) || removed_aliases.contains(&join.right_alias) {
                    removed_aliases.push(join.table.alias.clone());
                    false
                } else {
                    true
                }
            });
            if self.draft.joins.len() == previous_len {
                break;
            }
        }
        self.draft
            .columns
            .retain(|column| !removed_aliases.contains(&column.table_alias));
        self.draft
            .predicates
            .retain(|filter| !removed_aliases.contains(&filter.left_alias));
        self.draft
            .order_by
            .retain(|order| !removed_aliases.contains(&order.alias));
    }
}

fn parse_optional_number(value: &str, field: &str) -> Result<Option<u64>, String> {
    if value.trim().is_empty() {
        return Ok(None);
    }
    value
        .trim()
        .parse::<u64>()
        .map(Some)
        .map_err(|_| format!("{field} must be a non-negative whole number."))
}

fn non_empty(value: String) -> Option<String> {
    (!value.trim().is_empty()).then(|| value.trim().to_owned())
}
