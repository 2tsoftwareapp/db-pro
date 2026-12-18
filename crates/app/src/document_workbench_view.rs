use db_pro_core::ports::{
    DocumentAction, DocumentFieldChange, DocumentNamespace, DocumentResponse, FindDocuments, UpdateDocument,
};
use db_pro_ui::components::{Button, Input, Textarea};
use db_pro_ui::{RequestId, UiCommand};
use eframe::egui::{self, RichText};

use super::DbProApp;

impl DbProApp {
    pub(super) fn send_document_action(&mut self, action: DocumentAction) {
        let request_id = self.next_request_id();
        if let Some(connection_id) = self.query.document.start_request(request_id) {
            self.dispatch_command(UiCommand::Document {
                request_id,
                connection_id,
                action,
            });
        }
    }

    pub(super) fn on_document_response(
        &mut self,
        request_id: RequestId,
        connection_id: &str,
        response: DocumentResponse,
    ) {
        if self.query.changes.pending==Some(request_id){
            self.change_response(connection_id,Ok(response));
            return;
        }
        let refresh = self.query.document.apply(request_id, connection_id, response);
        if refresh {
            self.find_documents();
        }
    }

    pub(super) fn on_document_failed(&mut self, request_id: RequestId, message: String) {
        if self.query.changes.pending == Some(request_id) {
            let id = self.active_query_connection_id().unwrap_or_default().to_owned();
            self.change_response(&id, Err(message));
        } else {
            self.query.document.fail(request_id, message);
        }
    }

    fn find_documents(&mut self) {
        let (Some(database), Some(collection)) = (self.query.document.database.clone(), self.query.document.collection.clone())
        else {
            return;
        };
        self.query.document.aggregate_result = false;
        self.send_document_action(DocumentAction::Find(FindDocuments {
            namespace: DocumentNamespace { database, collection },
            filter: self.query.document.filter.clone(),
            sort: None,
            projection: None,
            limit: 100,
            skip: self.query.document.page.saturating_mul(100),
        }));
    }

    fn aggregate_documents(&mut self) {
        let (Some(database), Some(collection)) = (self.query.document.database.clone(), self.query.document.collection.clone())
        else {
            return;
        };
        self.query.document.aggregate_result = true;
        self.send_document_action(DocumentAction::Aggregate {
            namespace: DocumentNamespace { database, collection },
            pipeline: self.query.document.pipeline.clone(),
            limit: 100,
        });
    }

    fn submit_document_edit(&mut self, remove: bool) {
        let Some(index) = self.query.document.selected_document else {
            return;
        };
        let Some(record) = self.query.document.documents.get(index) else {
            return;
        };
        let Some(id_bson) = record.id_bson.clone() else {
            self.query.document.error = Some("Document has no _id and cannot be edited".into());
            return;
        };
        let (Some(database), Some(collection)) = (self.query.document.database.clone(), self.query.document.collection.clone())
        else {
            return;
        };
        let field = self.query.document.edit_field.clone();
        let expected_bson = record
            .fields
            .iter()
            .find(|item| item.name == field)
            .map(|item| item.bson.clone());
        let request = UpdateDocument {
            namespace: DocumentNamespace { database, collection },
            id_bson,
            changes: vec![DocumentFieldChange {
                field,
                expected_bson,
                replacement_extended_json: (!remove).then(|| self.query.document.edit_value.clone()),
            }],
        };
        if let Err(error) = request.validate() {
            self.query.document.error = Some(error.to_string());
            return;
        }
        self.query.document.confirm_update = false;
        self.send_document_action(DocumentAction::Update {
            request,
            confirmed: true,
        });
    }

    pub(super) fn draw_document_workbench(&mut self, ui: &mut egui::Ui) {
        self.draw_document_databases(ui);
        self.draw_document_collections(ui);
        if self.query.document.collection.is_none() {
            return;
        }
        self.draw_document_query(ui);
        self.draw_document_results(ui);
        self.draw_document_editor(ui);
    }

    fn draw_document_databases(&mut self, ui: &mut egui::Ui) {
        ui.heading("MongoDB documents");
        if self.query.document.pending_request.is_some() {
            ui.label(RichText::new("Loading…").color(self.theme.text_muted));
        }
        if let Some(error) = &self.query.document.error {
            ui.label(RichText::new(error).color(self.theme.danger));
        }
        if let Some(status) = &self.query.document.status {
            ui.label(RichText::new(status).color(self.theme.text_muted));
        }

        ui.add_space(crate::tokens::SPACE_MD);
        ui.label(RichText::new("DATABASES").color(self.theme.text_muted));
        if self.query.document.databases.is_empty()
            && self.query.document.pending_request.is_none()
            && self.query.document.error.is_none()
        {
            ui.label("No databases available for this account.");
        }
        let databases = self.query.document.databases.clone();
        ui.horizontal_wrapped(|ui| {
            for database in databases {
                if Button::new(self.theme).text(&database).show(ui).clicked() {
                    self.query.document.database = Some(database.clone());
                    self.query.document.collection = None;
                    self.query.document.collections.clear();
                    self.query.document.documents.clear();
                    self.send_document_action(DocumentAction::ListCollections { database });
                }
            }
        });
    }

    fn draw_document_collections(&mut self, ui: &mut egui::Ui) {
        if let Some(database) = &self.query.document.database {
            ui.add_space(crate::tokens::SPACE_SM);
            ui.label(RichText::new(format!("COLLECTIONS · {database}")).color(self.theme.text_muted));
            if self.query.document.collections.is_empty()
                && self.query.document.pending_request.is_none()
                && self.query.document.error.is_none()
            {
                ui.label("No collections available in this database.");
            }
            let collections = self.query.document.collections.clone();
            ui.horizontal_wrapped(|ui| {
                for collection in collections {
                    if Button::new(self.theme).text(&collection).show(ui).clicked() {
                        self.query.document.collection = Some(collection);
                        self.query.document.documents.clear();
                        self.query.document.page = 0;
                        self.find_documents();
                    }
                }
            });
        }
    }

    fn draw_document_query(&mut self, ui: &mut egui::Ui) {
        ui.add_space(crate::tokens::SPACE_MD);
        Input::new(&mut self.query.document.filter, r#"{"status":"active"}"#, self.theme)
            .label("Filter · Extended JSON")
            .id_salt("mongo_filter")
            .width(ui.available_width())
            .show(ui);
        ui.horizontal(|ui| {
            if Button::new(self.theme).text("Find documents").show(ui).clicked() {
                self.query.document.page = 0;
                self.find_documents();
            }
            if Button::new(self.theme).text("Refresh").show(ui).clicked() {
                self.find_documents();
            }
        });
        ui.add_space(crate::tokens::SPACE_SM);
        Textarea::new(&mut self.query.document.pipeline, r#"[{"$match":{}}]"#, self.theme)
            .label("Read-only aggregation pipeline")
            .min_rows(3)
            .show(ui);
        if Button::new(self.theme).text("Run aggregation").show(ui).clicked() {
            self.aggregate_documents();
        }
    }

    fn draw_document_results(&mut self, ui: &mut egui::Ui) {
        ui.add_space(crate::tokens::SPACE_MD);
        ui.label(RichText::new(format!("DOCUMENTS · {}", self.query.document.documents.len())).color(self.theme.text_muted));
        if !self.query.document.aggregate_result {
            ui.horizontal(|ui| {
                if self.query.document.page > 0 && Button::new(self.theme).text("Previous page").show(ui).clicked() {
                    self.query.document.page -= 1;
                    self.find_documents();
                }
                ui.label(format!("Page {}", self.query.document.page + 1));
                if self.query.document.documents.len() == 100 && Button::new(self.theme).text("Next page").show(ui).clicked()
                {
                    self.query.document.page += 1;
                    self.find_documents();
                }
            });
        }
        if self.query.document.documents.is_empty()
            && self.query.document.pending_request.is_none()
            && self.query.document.error.is_none()
        {
            ui.label("No documents match this request.");
        }
        let labels = self.query.document
            .documents
            .iter()
            .enumerate()
            .map(|(index, record)| {
                let id = record
                    .fields
                    .iter()
                    .find(|field| field.name == "_id")
                    .map(|field| field.extended_json.chars().take(56).collect::<String>())
                    .unwrap_or_else(|| "no _id".into());
                (index, format!("{} · {}", index + 1, id))
            })
            .collect::<Vec<_>>();
        ui.horizontal_wrapped(|ui| {
            for (index, label) in labels {
                if Button::new(self.theme).text(&label).show(ui).clicked() {
                    self.query.document.selected_document = Some(index);
                    self.query.document.edit_field.clear();
                    self.query.document.edit_value.clear();
                    self.query.document.confirm_update = false;
                }
            }
        });
    }

    fn draw_document_editor(&mut self, ui: &mut egui::Ui) {
        let Some(index) = self.query.document.selected_document else {
            return;
        };
        let Some(record) = self.query.document.documents.get(index) else {
            return;
        };
        let mut display = record.extended_json.clone();
        Textarea::new(&mut display, "", self.theme)
            .label("Selected document · canonical Extended JSON")
            .min_rows(4)
            .read_only(true)
            .show(ui);
        if self.query.document.aggregate_result
            || self.active_connection().is_some_and(|connection| connection.readonly)
            || record.id_bson.is_none()
        {
            ui.label(RichText::new("Editing is unavailable for this result.").color(self.theme.text_muted));
            return;
        }
        let fields = record
            .fields
            .iter()
            .filter(|field| field.name != "_id")
            .map(|field| (field.name.clone(), field.extended_json.clone()))
            .collect::<Vec<_>>();
        ui.horizontal_wrapped(|ui| {
            for (name, value) in fields {
                if Button::new(self.theme).text(&name).show(ui).clicked() {
                    self.query.document.edit_field = name;
                    self.query.document.edit_value = value;
                    self.query.document.confirm_update = false;
                }
            }
        });
        Input::new(&mut self.query.document.edit_field, "Top-level field name", self.theme)
            .label("Field")
            .id_salt("mongo_edit_field")
            .width(ui.available_width())
            .show(ui);
        Textarea::new(&mut self.query.document.edit_value, r#"{"$numberLong":"42"}"#, self.theme)
            .label("New value · Extended JSON")
            .min_rows(3)
            .show(ui);
        if self.query.document.confirm_update {
            let target = record
                .fields
                .iter()
                .find(|field| field.name == "_id")
                .map(|field| field.extended_json.as_str())
                .unwrap_or("unknown");
            ui.label(
                RichText::new(format!(
                    "Confirm update in {}.{} for _id {target}",
                    self.query.document.database.as_deref().unwrap_or_default(),
                    self.query.document.collection.as_deref().unwrap_or_default()
                ))
                .color(self.theme.text_muted),
            );
            ui.horizontal(|ui| {
                if Button::new(self.theme).text("Confirm set").show(ui).clicked() {
                    self.submit_document_edit(false);
                }
                if Button::new(self.theme).text("Confirm unset").show(ui).clicked() {
                    self.submit_document_edit(true);
                }
                if Button::new(self.theme).text("Cancel").show(ui).clicked() {
                    self.query.document.confirm_update = false;
                }
            });
        } else if Button::new(self.theme).text("Review field update").show(ui).clicked() {
            self.query.document.confirm_update = true;
        }
    }
}
