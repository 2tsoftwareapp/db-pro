//! Selecting objects and staging what the inspector form says.

use std::rc::Rc;

use db_pro_core::application::table_design::{plan_design, TABLE_PRIVILEGES};
use db_pro_core::domain::connection::DriverType;
use db_pro_core::domain::table_design::{
    ChangeOptions, DesignPlan, DesignTarget, ObjectChange, StagedChange, TableChange, TableSection,
};
use db_pro_core::domain::table_properties::{RowSecurity, TableProperties};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{App, AppContext as _, Context, Window};

use super::form_state::{FormSeed, FormState};
use super::forms::{blank, FormContext};
use super::model::{object_locks, server_spec, ObjectKey, ObjectList, ObjectSpec, StagedEdit};
use super::rows::{current_spec, filtered, rows, STAGED_GROUP};
use super::{QueryWorkbench, TablePropertiesState};

const OPEN_EDITS: &str = "Stage or reset the edits in the inspector first.";
const MAINTAIN: &str = "MAINTAIN";

impl TablePropertiesState {
    /// Refuses, and says why, while the inspector holds edits that would be lost.
    fn may_leave_form(&mut self) -> bool {
        self.notice = self.has_open_edits().then(|| OPEN_EDITS.to_owned());
        self.lists.mark_stale();
        self.notice.is_none()
    }

    fn select(&mut self, key: Option<ObjectKey>) {
        self.selected = key;
        self.form = None;
        self.lists.mark_stale();
    }

    /// The change the open form stands for, compared with what the server has.
    fn form_edit(&self, cx: &App) -> Result<StagedEdit, String> {
        let (Some(table), Some(form)) = (&self.loaded, &self.form) else {
            return Err("Select an object first.".to_owned());
        };
        let (to, options) = form.read(cx)?;
        Ok(StagedEdit {
            from: server_spec(table, &form.key),
            key: form.key.clone(),
            to: Some(to),
            options,
        })
    }

    /// A target that knows the staged columns, so other objects can use them.
    pub(super) fn design_target(&self, driver: DriverType) -> Option<DesignTarget> {
        let table = self.loaded.as_ref()?;
        let mut columns: Vec<_> = table.columns.iter().map(|column| column.name.clone()).collect();
        for change in self.staging.changes(false) {
            if let TableChange::Column(ObjectChange::Create(column) | ObjectChange::Alter { to: column, .. }) =
                change.change
            {
                columns.push(column.name);
            }
        }
        Some(DesignTarget {
            driver,
            schema: table.schema.clone(),
            table: table.table.clone(),
            columns,
        })
    }

    fn plan_edit(&self, driver: DriverType, edit: &StagedEdit) -> Result<DesignPlan, String> {
        let target = self.design_target(driver).ok_or("The table is not loaded.")?;
        let change = edit.change().ok_or("There is nothing to stage.")?;
        plan_design(&target, &[change])
    }

    /// The SQL of the selected object: what its change will run, or how to create it as it is.
    pub(super) fn inspector_sql(&self, driver: DriverType, cx: &App) -> Result<(&'static str, String), String> {
        let (Some(key), Some(table)) = (&self.selected, &self.loaded) else {
            return Err(String::new());
        };
        let staged = self.staging.get(key);
        let edit = match (&self.form, staged) {
            (Some(form), _) if form.is_dirty() || key.is_new() => self.form_edit(cx)?,
            (_, Some(staged)) => staged.clone(),
            _ => {
                let definition = StagedEdit {
                    key: key.clone(),
                    from: None,
                    to: server_spec(table, key),
                    options: ChangeOptions::default(),
                };
                return Ok(("Definition", self.plan_edit(driver, &definition)?.script()));
            }
        };
        Ok(("Staged SQL Preview", self.plan_edit(driver, &edit)?.script()))
    }

    fn form_seed(&self) -> Option<FormSeed> {
        let (key, table) = (self.selected.as_ref()?, self.loaded.as_ref()?);
        let spec = match current_spec(table, &self.staging, key) {
            Some(spec) => spec,
            None if key.is_new() => blank(key.list)?,
            None => return None,
        };
        let staged = self.staging.get(key);
        Some(FormSeed {
            key: key.clone(),
            spec,
            options: staged.map(|edit| edit.options.clone()),
            // A dropped object has nothing left to edit.
            locked: object_locks(table, key).edit.is_some() || staged.is_some_and(|edit| edit.to.is_none()),
        })
    }
}

impl QueryWorkbench {
    /// Creates the controls and tables the current state needs. Runs before every draw.
    pub(super) fn prepare_table_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_table_properties();
        let context = self.properties_form_context();
        let Some(state) = self.properties_mut() else {
            return;
        };
        let Some(table) = state.loaded.clone() else {
            return;
        };
        if state.filter.is_none() {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder("Filter…"));
            let subscription = cx.subscribe(&input, |workbench, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    if let Some(state) = workbench.properties_mut() {
                        state.lists.mark_stale();
                    }
                    cx.notify();
                }
            });
            state.filter = Some((input, subscription));
        }
        if state.form.is_none() {
            if let (Some(mut seed), Some(context)) = (state.form_seed(), context) {
                seed.locked |= state.section.edit_blocker(context.driver).is_some();
                state.form = Some(FormState::open(seed, context, window, cx));
            }
        }
        if state.lists.take_stale() {
            show_lists(state, &table, window, cx);
        }
    }

    fn properties_form_context(&self) -> Option<FormContext> {
        let table = self.table_preview.as_ref()?.properties.loaded.as_ref()?;
        let summary = self.active_tab().query_schema.summary.as_ref();
        let grants = table.access.iter().flat_map(|access| &access.grants);
        let knows_maintain = grants
            .flat_map(|grant| &grant.spec.privileges)
            .any(|name| name == MAINTAIN);
        Some(FormContext {
            driver: self.properties_driver()?,
            tables: summary.map_or_else(Vec::new, |summary| {
                let tables = summary.table_details.iter();
                tables.map(|table| (table.schema.clone(), table.name.clone())).collect()
            }),
            roles: table
                .access
                .as_ref()
                .map(|access| access.roles.clone())
                .unwrap_or_default(),
            privileges: TABLE_PRIVILEGES
                .into_iter()
                .filter(|name| *name != MAINTAIN || knows_maintain)
                .collect(),
        })
    }

    pub(super) fn on_properties_form_changed(&mut self, cx: &mut Context<Self>) {
        if let Some(state) = self.properties_mut() {
            if let Some(form) = &mut state.form {
                form.sync_dirty(cx);
            }
            state.notice = None;
        }
        cx.notify();
    }

    pub(super) fn set_properties_section(&mut self, section: TableSection, cx: &mut Context<Self>) {
        if let Some(state) = self.properties_mut() {
            if state.section != section && state.may_leave_form() {
                state.section = section;
                state.group = None;
                state.select(None);
            }
        }
        cx.notify();
    }

    pub(super) fn set_properties_group(&mut self, group: Option<String>, cx: &mut Context<Self>) {
        if let Some(state) = self.properties_mut() {
            state.group = group;
            state.lists.mark_stale();
        }
        cx.notify();
    }

    pub(super) fn select_properties_object(&mut self, key: ObjectKey, cx: &mut Context<Self>) {
        if let Some(state) = self.properties_mut() {
            if state.selected.as_ref() == Some(&key) {
                return;
            }
            if state.may_leave_form() {
                state.select(Some(key));
            }
        }
        cx.notify();
    }

    pub(super) fn new_properties_object(&mut self, list: ObjectList, cx: &mut Context<Self>) {
        if let Some(state) = self.properties_mut() {
            if state.may_leave_form() {
                let key = state.staging.new_key(list);
                state.select(Some(key));
            }
        }
        cx.notify();
    }

    pub(super) fn check_properties_field(&mut self, id: &str, checked: bool, cx: &mut Context<Self>) {
        if let Some(form) = self.properties_mut().and_then(|state| state.form.as_mut()) {
            form.set_checked(id, checked);
        }
        self.on_properties_form_changed(cx);
    }

    /// Puts the form back to what it was opened with; an unstaged new object goes away.
    pub(super) fn reset_properties_form(&mut self, cx: &mut Context<Self>) {
        if let Some(state) = self.properties_mut() {
            state.notice = None;
            let unstaged = |key: &ObjectKey| key.is_new() && state.staging.get(key).is_none();
            let keep = state.selected.clone().filter(|key| !unstaged(key));
            state.select(keep);
        }
        cx.notify();
    }

    pub(super) fn stage_properties_form(&mut self, cx: &mut Context<Self>) {
        let Some(driver) = self.properties_driver() else {
            return;
        };
        let Some(state) = self.properties_mut() else {
            return;
        };
        // A change is only staged when it can be turned into SQL.
        let outcome = state.form_edit(cx).and_then(|edit| {
            if edit.from != edit.to {
                state.plan_edit(driver, &edit)?;
            }
            Ok(edit)
        });
        match outcome {
            Ok(edit) => {
                let key = edit.key.clone();
                state.staging.put(edit);
                state.notice = None;
                state.select(Some(key));
            }
            Err(reason) => {
                if let Some(form) = &mut state.form {
                    form.error = Some(reason);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn stage_properties_drop(&mut self, cx: &mut Context<Self>) {
        if let Some(state) = self.properties_mut() {
            let from = state
                .loaded
                .as_ref()
                .zip(state.selected.as_ref())
                .and_then(|(table, key)| server_spec(table, key));
            if let (Some(from), Some(key)) = (from, state.selected.clone()) {
                state.staging.put(StagedEdit {
                    options: drop_options(&from),
                    key: key.clone(),
                    from: Some(from),
                    to: None,
                });
                state.notice = None;
                state.select(Some(key));
            }
        }
        cx.notify();
    }

    /// Takes back whatever is staged for the selected object.
    pub(super) fn unstage_properties_object(&mut self, cx: &mut Context<Self>) {
        if let Some(state) = self.properties_mut() {
            if let Some(key) = state.selected.clone() {
                state.staging.remove(&key);
                state.notice = None;
                state.select(Some(key).filter(|key| !key.is_new()));
            }
        }
        cx.notify();
    }

    pub(super) fn discard_properties_changes(&mut self, cx: &mut Context<Self>) {
        if let Some(state) = self.properties_mut() {
            state.discard_edits();
        }
        cx.notify();
    }

    pub(super) fn stage_row_security(&mut self, change: impl FnOnce(&mut RowSecurity), cx: &mut Context<Self>) {
        if let Some(state) = self.properties_mut() {
            if let Some(server) = state.server_security() {
                let mut to = state.staging.security(server);
                change(&mut to);
                state.staging.set_security(server, to);
            }
        }
        cx.notify();
    }
}

impl TablePropertiesState {
    pub(super) fn server_security(&self) -> Option<RowSecurity> {
        Some(self.loaded.as_ref()?.access.as_ref()?.security)
    }
}

/// Dropping an index can avoid locking the table; the planner ignores the option elsewhere.
fn drop_options(from: &ObjectSpec) -> ChangeOptions {
    ChangeOptions {
        concurrently: matches!(from, ObjectSpec::Index(_)),
        ..ChangeOptions::default()
    }
}

fn show_lists(
    state: &mut TablePropertiesState,
    table: &Rc<TableProperties>,
    window: &mut Window,
    cx: &mut Context<QueryWorkbench>,
) {
    let query = state
        .filter
        .as_ref()
        .map(|(input, _)| input.read(cx).value().to_string())
        .unwrap_or_default();
    // The last staged change can be taken back while its chip is active.
    if state.group.as_deref() == Some(STAGED_GROUP) && state.staging.count_in(state.section) == 0 {
        state.group = None;
    }
    for &list in ObjectList::of_section(state.section) {
        let shown = filtered(rows(table, &state.staging, list), state.group.as_deref(), &query);
        state.lists.show(list, shown, state.selected.as_ref(), window, cx);
    }
}

/// Everything staged, as the planner wants it.
pub(super) fn staged_plan(
    state: &TablePropertiesState,
    driver: DriverType,
    cascade: bool,
) -> Result<DesignPlan, String> {
    let changes: Vec<StagedChange> = state.staging.changes(cascade);
    let target = state.design_target(driver).ok_or("The table is not loaded.")?;
    plan_design(&target, &changes)
}
