use db_pro_core::ports::{
    DocumentAction, DocumentField, DocumentFieldChange, DocumentNamespace, DocumentRecord, DocumentResponse,
    DocumentUpdateOutcome, FindDocuments, UpdateDocument,
};
use db_pro_protocol::{RequestId, TaskBridgeSender, UiCommand, UiConnectionSummary, UiEvent};
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputState, Textarea, TextareaState},
    label::Label,
    scroll::ScrollableElement as _,
    spinner::Spinner,
    ActiveTheme as _,
};
use gpui_kit::{
    div, px, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _, Window,
};

pub(crate) struct MongoWorkbench {
    bridge: TaskBridgeSender,
    connection: UiConnectionSummary,
    pending: Option<RequestId>,
    databases: Vec<String>,
    database: Option<String>,
    collections: Vec<String>,
    collection: Option<String>,
    documents: Vec<DocumentRecord>,
    selected: Option<usize>,
    aggregate_result: bool,
    page: u64,
    filter: Entity<InputState>,
    pipeline: Entity<TextareaState>,
    edit_field: Entity<InputState>,
    edit_value: Entity<TextareaState>,
    confirming: bool,
    error: Option<String>,
    notice: Option<String>,
}

#[derive(Clone, Copy)]
pub(crate) enum MongoCaptureState {
    Normal,
    Loading,
    Error,
    Empty,
}

impl MongoWorkbench {
    pub(crate) fn seed_capture(&mut self, state: MongoCaptureState, cx: &mut Context<Self>) {
        self.pending = None;
        self.error = None;
        self.databases = vec!["app".into()];
        self.database = Some("app".into());
        self.collections = vec!["users".into(), "events".into()];
        self.collection = Some("users".into());
        self.documents.clear();
        self.selected = None;
        match state {
            MongoCaptureState::Normal => {
                self.documents.push(DocumentRecord {
                    bson: Vec::new(),
                    extended_json: r#"{"_id":"sample-1","name":"Ada","role":"admin"}"#.into(),
                    id_bson: None,
                    fields: vec![
                        DocumentField {
                            name: "_id".into(),
                            bson: Vec::new(),
                            extended_json: r#""sample-1""#.into(),
                        },
                        DocumentField {
                            name: "name".into(),
                            bson: Vec::new(),
                            extended_json: r#""Ada""#.into(),
                        },
                    ],
                });
                self.selected = Some(0);
            }
            MongoCaptureState::Loading => self.pending = Some(self.bridge.next_request_id()),
            MongoCaptureState::Error => self.error = Some("MongoDB query failed; check the filter and retry".into()),
            MongoCaptureState::Empty => {}
        }
        cx.notify();
    }

    pub(crate) fn new(
        bridge: TaskBridgeSender,
        connection: UiConnectionSummary,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder(r#"{"status":"active"}"#));
        filter.update(cx, |state, cx| state.set_value("{}", window, cx));
        let pipeline = cx.new(|cx| TextareaState::new(window, cx).placeholder(r#"[{"$match":{}}]"#));
        pipeline.update(cx, |state, cx| state.set_value("[{\"$match\":{}}]", window, cx));
        let edit_field = cx.new(|cx| InputState::new(window, cx).placeholder("Top-level field"));
        let edit_value = cx.new(|cx| TextareaState::new(window, cx).placeholder(r#"{"$numberLong":"42"}"#));
        let mut panel = Self {
            bridge,
            connection,
            pending: None,
            databases: Vec::new(),
            database: None,
            collections: Vec::new(),
            collection: None,
            documents: Vec::new(),
            selected: None,
            aggregate_result: false,
            page: 0,
            filter,
            pipeline,
            edit_field,
            edit_value,
            confirming: false,
            error: None,
            notice: None,
        };
        panel.send(DocumentAction::ListDatabases, cx);
        panel
    }

    fn send(&mut self, action: DocumentAction, cx: &mut Context<Self>) {
        let request_id = self.bridge.next_request_id();
        self.pending = Some(request_id);
        self.error = None;
        if self
            .bridge
            .send(UiCommand::Document {
                request_id,
                connection_id: self.connection.id.clone(),
                action,
            })
            .is_err()
        {
            self.pending = None;
            self.error = Some("Runtime command channel is closed".into());
        }
        cx.notify();
    }

    fn select_database(&mut self, database: String, cx: &mut Context<Self>) {
        self.database = Some(database.clone());
        self.collection = None;
        self.collections.clear();
        self.documents.clear();
        self.selected = None;
        self.page = 0;
        self.send(DocumentAction::ListCollections { database }, cx);
    }

    fn select_collection(&mut self, collection: String, cx: &mut Context<Self>) {
        self.collection = Some(collection);
        self.page = 0;
        self.find(cx);
    }

    fn find(&mut self, cx: &mut Context<Self>) {
        let (Some(database), Some(collection)) = (self.database.clone(), self.collection.clone()) else {
            return;
        };
        self.aggregate_result = false;
        let filter = self.filter.read(cx).value().to_string();
        self.send(
            DocumentAction::Find(FindDocuments {
                namespace: DocumentNamespace { database, collection },
                filter,
                sort: None,
                projection: None,
                limit: 100,
                skip: self.page.saturating_mul(100),
            }),
            cx,
        );
    }

    fn aggregate(&mut self, cx: &mut Context<Self>) {
        let (Some(database), Some(collection)) = (self.database.clone(), self.collection.clone()) else {
            return;
        };
        self.aggregate_result = true;
        let pipeline = self.pipeline.read(cx).value().to_string();
        self.send(
            DocumentAction::Aggregate {
                namespace: DocumentNamespace { database, collection },
                pipeline,
                limit: 100,
            },
            cx,
        );
    }

    fn select_document(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = Some(index);
        self.confirming = false;
        self.edit_field.update(cx, |state, cx| state.set_value("", window, cx));
        self.edit_value.update(cx, |state, cx| state.set_value("", window, cx));
        cx.notify();
    }

    fn select_field(&mut self, name: String, value: String, window: &mut Window, cx: &mut Context<Self>) {
        self.edit_field
            .update(cx, |state, cx| state.set_value(name, window, cx));
        self.edit_value
            .update(cx, |state, cx| state.set_value(value, window, cx));
        self.confirming = false;
        cx.notify();
    }

    fn update(&mut self, remove: bool, cx: &mut Context<Self>) {
        let Some(index) = self.selected else { return };
        let Some(record) = self.documents.get(index) else {
            return;
        };
        let Some(id_bson) = record.id_bson.clone() else {
            self.error = Some("Document has no _id".into());
            cx.notify();
            return;
        };
        let (Some(database), Some(collection)) = (self.database.clone(), self.collection.clone()) else {
            return;
        };
        let field = self.edit_field.read(cx).value().to_string();
        let expected_bson = record
            .fields
            .iter()
            .find(|item| item.name == field)
            .map(|item| item.bson.clone());
        let replacement_extended_json = (!remove).then(|| self.edit_value.read(cx).value().to_string());
        let request = UpdateDocument {
            namespace: DocumentNamespace { database, collection },
            id_bson,
            changes: vec![DocumentFieldChange {
                field,
                expected_bson,
                replacement_extended_json,
            }],
        };
        if let Err(error) = request.validate() {
            self.error = Some(error.to_string());
            cx.notify();
            return;
        }
        self.confirming = false;
        self.send(
            DocumentAction::Update {
                request,
                confirmed: true,
            },
            cx,
        );
    }

    pub(crate) fn on_event(&mut self, event: &UiEvent, cx: &mut Context<Self>) -> bool {
        match event {
            UiEvent::Document {
                request_id,
                connection_id,
                response,
            } if self.pending == Some(*request_id) && connection_id == &self.connection.id => {
                self.pending = None;
                self.error = None;
                match response {
                    DocumentResponse::Databases(names) => self.databases = names.clone(),
                    DocumentResponse::Collections { database, names } if self.database.as_ref() == Some(database) => {
                        self.collections = names.clone();
                    }
                    DocumentResponse::Collections { .. } => return false,
                    DocumentResponse::Documents(records) => {
                        self.documents = records.clone();
                        self.selected = None;
                    }
                    DocumentResponse::Updated(outcome) => {
                        self.notice = Some(match outcome {
                            DocumentUpdateOutcome::Updated => "Document updated".into(),
                            DocumentUpdateOutcome::Conflict => "Document changed; refresh before editing".into(),
                            DocumentUpdateOutcome::NotFound => "Document no longer exists".into(),
                            DocumentUpdateOutcome::Unknown => "Write outcome unknown; refresh before retrying".into(),
                        });
                        if *outcome == DocumentUpdateOutcome::Updated {
                            self.find(cx);
                        }
                    }
                }
                cx.notify();
                true
            }
            UiEvent::DocumentFailed { request_id, message } if self.pending == Some(*request_id) => {
                self.pending = None;
                self.error = Some(message.clone());
                cx.notify();
                true
            }
            _ => false,
        }
    }
}

impl MongoWorkbench {
    fn render_status(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut content = div().flex().flex_col().gap_3().child(Label::new("MongoDB documents"));
        if self.pending.is_some() {
            content = content.child(Spinner::new());
        }
        if let Some(error) = &self.error {
            content = content.child(Label::new(error.clone()).text_color(cx.theme().danger));
        }
        if let Some(notice) = &self.notice {
            content = content.child(Label::new(notice.clone()));
        }
        content
    }

    fn render_namespaces(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut content = div().flex().flex_col().gap_3();
        content = content.child(Label::new("Databases"));
        if self.databases.is_empty() && self.pending.is_none() && self.error.is_none() {
            content = content.child(Label::new("No databases available for this account."));
        }
        let mut database_buttons = div().flex().flex_wrap().gap_2();
        for database in &self.databases {
            let name = database.clone();
            database_buttons = database_buttons.child(
                Button::new(format!("mongo-db-{name}"))
                    .secondary()
                    .label(name.clone())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_database(name.clone(), cx);
                    })),
            );
        }
        content = content.child(database_buttons);
        if let Some(database) = &self.database {
            content = content.child(Label::new(format!("Collections · {database}")));
            if self.collections.is_empty() && self.pending.is_none() && self.error.is_none() {
                content = content.child(Label::new("No collections in this database."));
            }
            let mut buttons = div().flex().flex_wrap().gap_2();
            for collection in &self.collections {
                let name = collection.clone();
                buttons = buttons.child(
                    Button::new(format!("mongo-coll-{name}"))
                        .secondary()
                        .label(name.clone())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.select_collection(name.clone(), cx);
                        })),
                );
            }
            content = content.child(buttons);
        }
        content
    }

    fn render_documents(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut content = div().flex().flex_col().gap_3();
        if self.collection.is_some() {
            content = content
                .child(Label::new("Filter · Extended JSON"))
                .child(Input::new(&self.filter))
                .child(
                    Button::new("mongo-find")
                        .primary()
                        .label("Find documents")
                        .on_click(cx.listener(|this, _, _, cx| this.find(cx))),
                )
                .child(Label::new("Read-only aggregation pipeline"))
                .child(div().h(px(90.)).child(Textarea::new(&self.pipeline)))
                .child(
                    Button::new("mongo-aggregate")
                        .secondary()
                        .label("Run aggregation")
                        .on_click(cx.listener(|this, _, _, cx| this.aggregate(cx))),
                )
                .child(Label::new(format!("Documents · {}", self.documents.len())));
            if !self.aggregate_result {
                let page = self.page;
                let mut paging = div().flex().items_center().gap_2();
                if page > 0 {
                    paging = paging.child(
                        Button::new("mongo-previous-page")
                            .secondary()
                            .label("Previous page")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.page -= 1;
                                this.find(cx);
                            })),
                    );
                }
                paging = paging.child(Label::new(format!("Page {}", page + 1)));
                if self.documents.len() == 100 {
                    paging = paging.child(Button::new("mongo-next-page").secondary().label("Next page").on_click(
                        cx.listener(|this, _, _, cx| {
                            this.page += 1;
                            this.find(cx);
                        }),
                    ));
                }
                content = content.child(paging);
            }
            if self.documents.is_empty() && self.pending.is_none() && self.error.is_none() {
                content = content.child(Label::new("No documents match this request."));
            }
            let mut documents = div().flex().flex_wrap().gap_2();
            for (index, record) in self.documents.iter().enumerate() {
                let id = record
                    .fields
                    .iter()
                    .find(|field| field.name == "_id")
                    .map(|field| field.extended_json.chars().take(42).collect::<String>())
                    .unwrap_or_else(|| "no _id".into());
                documents = documents.child(
                    Button::new(format!("mongo-doc-{index}"))
                        .secondary()
                        .label(format!("{} · {id}", index + 1))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.select_document(index, window, cx);
                        })),
                );
            }
            content = content.child(documents);
        }
        content
    }

    fn render_selected(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut content = div().flex().flex_col().gap_3();
        if let Some(record) = self.selected.and_then(|index| self.documents.get(index)) {
            content = content
                .child(Label::new("Selected document · canonical Extended JSON"))
                .child(div().w_full().child(Label::new(record.extended_json.clone())));
            if !self.aggregate_result && !self.connection.readonly && record.id_bson.is_some() {
                content = content.child(self.render_edit_form(record, cx));
            } else {
                content = content.child(Label::new("Editing is unavailable for this result."));
            }
        }
        content
    }

    fn render_edit_form(&self, record: &DocumentRecord, cx: &mut Context<Self>) -> impl IntoElement {
        let mut content = div().flex().flex_col().gap_3();
        let mut fields = div().flex().flex_wrap().gap_2();
        for field in record.fields.iter().filter(|field| field.name != "_id") {
            let name = field.name.clone();
            let value = field.extended_json.clone();
            fields = fields.child(
                Button::new(format!("mongo-field-{name}"))
                    .secondary()
                    .label(name.clone())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select_field(name.clone(), value.clone(), window, cx);
                    })),
            );
        }
        content = content
            .child(fields)
            .child(Label::new("Top-level field"))
            .child(Input::new(&self.edit_field))
            .child(Label::new("Replacement value · Extended JSON"))
            .child(div().h(px(90.)).child(Textarea::new(&self.edit_value)));
        if self.confirming {
            let target = record
                .fields
                .iter()
                .find(|field| field.name == "_id")
                .map(|field| field.extended_json.clone())
                .unwrap_or_default();
            let namespace = format!(
                "{}.{}",
                self.database.as_deref().unwrap_or_default(),
                self.collection.as_deref().unwrap_or_default()
            );
            content = content
                .child(Label::new(format!("Confirm update in {namespace} for _id {target}")))
                .child(
                    Button::new("mongo-confirm-set")
                        .primary()
                        .label("Confirm set")
                        .on_click(cx.listener(|this, _, _, cx| this.update(false, cx))),
                )
                .child(
                    Button::new("mongo-confirm-unset")
                        .secondary()
                        .label("Confirm unset")
                        .on_click(cx.listener(|this, _, _, cx| this.update(true, cx))),
                )
                .child(
                    Button::new("mongo-cancel-update")
                        .secondary()
                        .label("Cancel")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.confirming = false;
                            cx.notify();
                        })),
                );
        } else {
            content = content.child(
                Button::new("mongo-review-update")
                    .secondary()
                    .label("Review field update")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.confirming = true;
                        cx.notify();
                    })),
            );
        }
        content
    }
}

impl Render for MongoWorkbench {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .w_full()
            .h_full()
            .overflow_y_scrollbar()
            .child(self.render_status(cx))
            .child(self.render_namespaces(cx))
            .child(self.render_documents(cx))
            .child(self.render_selected(cx))
    }
}
