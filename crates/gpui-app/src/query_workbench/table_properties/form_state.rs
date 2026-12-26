//! The controls of the open inspector form.

use db_pro_core::domain::table_design::ChangeOptions;
use gpui_kit::component::{
    input::{InputEvent, InputState, TextareaState},
    searchable_list::SearchableVec,
    select::{SelectEvent, SelectState},
    IndexPath,
};
use gpui_kit::{App, AppContext as _, Context, Entity, EventEmitter, Subscription, Window};

use super::forms::{fields, is_visible, read, read_options, Field, FieldKind, FormContext, FormValues};
use super::model::{ObjectKey, ObjectSpec};
use super::QueryWorkbench;

/// Lists up to this long are read faster than searched.
const SHORT_CHOICE: usize = 8;

pub(super) type ChoiceState = SelectState<SearchableVec<String>>;

pub(super) enum Control {
    Text(Entity<InputState>),
    Code(Entity<TextareaState>),
    Choice(Entity<ChoiceState>),
    Check(bool),
}

pub(super) struct FormField {
    pub(super) field: Field,
    pub(super) control: Control,
}

pub(super) struct FormState {
    pub(super) key: ObjectKey,
    /// What the form was opened with.
    base: ObjectSpec,
    pub(super) context: FormContext,
    fields: Vec<FormField>,
    opened_with: FormValues,
    dirty: bool,
    pub(super) error: Option<String>,
    _subscriptions: Vec<Subscription>,
}

/// What a form opens with: the object, and the options it was staged with.
pub(super) struct FormSeed {
    pub(super) key: ObjectKey,
    pub(super) spec: ObjectSpec,
    pub(super) options: Option<ChangeOptions>,
    pub(super) locked: bool,
}

impl FormState {
    pub(super) fn open(
        seed: FormSeed,
        context: FormContext,
        window: &mut Window,
        cx: &mut Context<QueryWorkbench>,
    ) -> Self {
        let mut described = fields(&seed.spec, seed.key.is_new(), &context);
        for field in &mut described {
            field.enabled &= !seed.locked;
            if let Some(options) = &seed.options {
                match field.id {
                    "concurrently" => field.value = options.concurrently.to_string(),
                    "using" => field.value = options.using.clone().unwrap_or_default(),
                    _ => {}
                }
            }
        }
        let opened_with = described.iter().collect();
        let mut subscriptions = Vec::new();
        let fields = described
            .into_iter()
            .map(|field| FormField {
                control: create_control(&field, &mut subscriptions, window, cx),
                field,
            })
            .collect();
        Self {
            key: seed.key,
            base: seed.spec,
            context,
            fields,
            opened_with,
            dirty: false,
            error: None,
            _subscriptions: subscriptions,
        }
    }

    pub(super) fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub(super) fn base(&self) -> &ObjectSpec {
        &self.base
    }

    /// Fields that apply to the current input, in order.
    pub(super) fn visible_fields(&self, cx: &App) -> Vec<&FormField> {
        let values = self.values(cx);
        self.fields
            .iter()
            .filter(|item| is_visible(item.field.id, &values))
            .collect()
    }

    fn values(&self, cx: &App) -> FormValues {
        let mut values = FormValues::default();
        for FormField { field, control } in &self.fields {
            values.set(
                field.id,
                match control {
                    Control::Text(input) => input.read(cx).value().to_string(),
                    Control::Code(area) => area.read(cx).value().to_string(),
                    Control::Choice(select) => select.read(cx).selected_value().cloned().unwrap_or_default(),
                    Control::Check(checked) => checked.to_string(),
                },
            );
        }
        values
    }

    pub(super) fn read(&self, cx: &App) -> Result<(ObjectSpec, ChangeOptions), String> {
        let values = self.values(cx);
        Ok((read(&self.base, &values, &self.context)?, read_options(&values)))
    }

    pub(super) fn set_checked(&mut self, id: &str, checked: bool) {
        if let Some(item) = self.fields.iter_mut().find(|item| item.field.id == id) {
            item.control = Control::Check(checked);
        }
    }

    /// Typing a value back to what it was leaves nothing to stage.
    pub(super) fn sync_dirty(&mut self, cx: &App) {
        self.dirty = self.values(cx) != self.opened_with;
        self.error = None;
    }
}

fn create_control(
    field: &Field,
    subscriptions: &mut Vec<Subscription>,
    window: &mut Window,
    cx: &mut Context<QueryWorkbench>,
) -> Control {
    let value = field.value.clone();
    match &field.kind {
        FieldKind::Check => Control::Check(value == "true"),
        FieldKind::Text => {
            let input = cx.new(|cx| {
                let mut input = InputState::new(window, cx).placeholder(field.placeholder);
                input.set_value(&value, window, cx);
                input
            });
            subscriptions.push(watch(&input, cx));
            Control::Text(input)
        }
        FieldKind::Code => {
            let area = cx.new(|cx| {
                let mut area = TextareaState::new(window, cx).placeholder(field.placeholder);
                area.set_value(&value, window, cx);
                area
            });
            subscriptions.push(watch(&area, cx));
            Control::Code(area)
        }
        FieldKind::Choice(options) => {
            let selected = options.iter().position(|option| *option == value).map(IndexPath::new);
            let searchable = options.len() > SHORT_CHOICE;
            let options = SearchableVec::new(options.clone());
            let select = cx.new(|cx| SelectState::new(options, selected, window, cx).searchable(searchable));
            subscriptions.push(cx.subscribe(
                &select,
                |workbench, _, event: &SelectEvent<SearchableVec<String>>, cx| {
                    if matches!(event, SelectEvent::Confirm(_)) {
                        workbench.on_properties_form_changed(cx);
                    }
                },
            ));
            Control::Choice(select)
        }
    }
}

fn watch<T: EventEmitter<InputEvent> + 'static>(entity: &Entity<T>, cx: &mut Context<QueryWorkbench>) -> Subscription {
    cx.subscribe(entity, |workbench, _, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            workbench.on_properties_form_changed(cx);
        }
    })
}
