use super::*;

fn foreign_key_row(definition: &str) -> ForeignKeyRow {
    ForeignKeyRow {
        spec: ForeignKeySpec::default(),
        definition: definition.to_owned(),
        indexed: true,
        from_parent: false,
    }
}

#[test]
fn a_key_the_form_cannot_express_is_locked() {
    let plain = foreign_key(foreign_key_row("FOREIGN KEY (a) REFERENCES t(id) ON DELETE SET NULL"));
    assert_eq!(plain.locked, None);
    for definition in [
        "FOREIGN KEY (a, b) REFERENCES t(a, b) ON DELETE SET NULL (a)",
        "FOREIGN KEY (a, PERIOD b) REFERENCES t(a, PERIOD b)",
        "FOREIGN KEY (a) REFERENCES t(id) NOT ENFORCED",
    ] {
        assert!(
            foreign_key(foreign_key_row(definition)).locked.is_some(),
            "{definition}"
        );
    }
}

#[test]
fn a_constraint_trigger_is_readable_but_locked() {
    let row = TriggerRow {
        name: "late".into(),
        definition: "CREATE CONSTRAINT TRIGGER late AFTER INSERT ON s.t DEFERRABLE INITIALLY DEFERRED \
                     FOR EACH ROW EXECUTE FUNCTION f()"
            .into(),
        mode: TriggerMode::Origin,
        comment: None,
        is_constraint: true,
        from_parent: false,
    };
    let read = trigger(row);
    assert_eq!(read.spec.events, "INSERT");
    assert_eq!(read.spec.action, "f()");
    assert!(read.locked.is_some());
}

#[test]
fn an_unreadable_constraint_keeps_its_server_text() {
    let row = ConstraintRow {
        name: "c".into(),
        kind: ConstraintKind::Check,
        definition: "SOMETHING NEW".into(),
        deferrable: false,
        initially_deferred: false,
        validated: true,
        comment: None,
        index_method: None,
    };
    assert_eq!(constraint(row).spec.expression, "SOMETHING NEW");
}
