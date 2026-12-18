use super::*;
use db_pro_core::application::sql_builder::{FilterOp, SortClause, SortDir, TableFilter};
use db_pro_core::domain::masking::CloneMask;
use db_pro_core::domain::subset_clone::{SubsetCloneRecipe, SubsetTarget};
use rusqlite::params;
use uuid::Uuid;

fn fixture() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("
        PRAGMA foreign_keys = ON;
        CREATE TABLE customers(id INTEGER PRIMARY KEY, created_at INTEGER, email TEXT UNIQUE NOT NULL, phone TEXT, full_name TEXT);
        CREATE TABLE addresses(id INTEGER PRIMARY KEY, customer INTEGER NOT NULL REFERENCES customers, address TEXT);
        CREATE TABLE orders(id INTEGER PRIMARY KEY, customer INTEGER NOT NULL REFERENCES customers, email TEXT, name TEXT);
        CREATE TABLE products(id INTEGER PRIMARY KEY, sku TEXT, category INTEGER REFERENCES categories);
        CREATE TABLE categories(id INTEGER PRIMARY KEY, parent INTEGER REFERENCES categories);
        CREATE TABLE order_items(order_id INTEGER REFERENCES orders, product_id INTEGER REFERENCES products,
            PRIMARY KEY(order_id,product_id));
        INSERT INTO categories VALUES (1,2),(2,1);
        INSERT INTO products VALUES (1,'O''Brien',1),(2,'unused',NULL);
    ").unwrap();
    for id in 1..=65 {
        let email = format!("customer{id}@example.org");
        let name = format!("Casey Jones {id}");
        conn.execute(
            "INSERT INTO customers VALUES (?1, ?1, ?2, ?3, ?4)",
            params![id, email, format!("+1 202 555 {id:04}"), name],
        )
        .unwrap();
        conn.execute("INSERT INTO orders VALUES (?1,?1,?2,?3)", params![id, email, name])
            .unwrap();
        conn.execute("INSERT INTO addresses VALUES (?1,?1,'441 Oak Street')", [id])
            .unwrap();
        conn.execute("INSERT INTO order_items VALUES (?,1)", [id]).unwrap();
    }
    conn
}

fn request() -> SubsetRequest {
    let mut recipe = SubsetCloneRecipe::new("customers", 50);
    recipe.filters.push(TableFilter {
        column: "created_at".into(),
        op: FilterOp::Gt,
        value: CellValue::Int64(3),
    });
    recipe.order_by.push(SortClause {
        column: "created_at".into(),
        direction: SortDir::Desc,
    });
    recipe.child_depth = 2;
    SubsetRequest {
        recipe,
        project_salt: "test project".into(),
    }
}

fn check_target(conn: &Connection) {
    let count = |sql| conn.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(count("SELECT count(*) FROM pragma_foreign_key_check"), 0);
    assert_eq!(count("SELECT count(*) FROM customers"), 50);
    assert_eq!(count("SELECT min(id) FROM customers"), 16);
    assert_eq!(count("SELECT count(*) FROM order_items"), 50);
    assert_eq!(count("SELECT count(*) FROM products WHERE sku='O''Brien'"), 1);
    assert_eq!(count("SELECT count(*) FROM products"), 1);
    assert_eq!(count("SELECT count(*) FROM categories WHERE parent IS NOT NULL"), 2);
    assert_eq!(
        count("SELECT count(*) FROM addresses WHERE address <> '441 Oak Street'"),
        50
    );
    assert_eq!(
        count(
            "SELECT count(*) FROM customers c JOIN orders o ON o.customer=c.id
        WHERE o.email=c.email AND o.name=c.full_name AND o.name NOT LIKE 'Casey Jones %'
        AND o.email LIKE '%@example.invalid' AND c.phone LIKE '+000%'"
        ),
        50
    );
    for id in 1..=65 {
        let leaks: i64 = conn
            .query_row(
                "SELECT count(*) FROM customers WHERE email=? OR phone=?",
                params![format!("customer{id}@example.org"), format!("+1 202 555 {id:04}")],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(leaks, 0);
    }
}

#[test]
fn ecommerce_sqlite_and_replayed_dump_preserve_keys_without_pii() {
    let source = fixture();
    let dir = std::env::temp_dir().join(Uuid::new_v4().to_string());
    std::fs::create_dir(&dir).unwrap();
    let recipe_file = dir.join("clone.yaml");
    std::fs::write(&recipe_file, request().recipe.to_yaml().unwrap()).unwrap();
    let mut loaded = request();
    loaded.recipe = SubsetCloneRecipe::parse(&std::fs::read_to_string(recipe_file).unwrap()).unwrap();
    assert!(loaded.recipe == request().recipe);
    let db = dir.join("sample.sqlite");
    let dump = dir.join("sample.sql");
    let report = write_subset(extract(&source, loaded).unwrap(), SubsetTarget::Sqlite(db.clone())).unwrap();
    assert!(report.has_cycles);
    assert_eq!(report.tables, 6);
    assert_eq!(report.rows, 203);
    check_target(&Connection::open(&db).unwrap());
    write_subset(
        extract(&source, request()).unwrap(),
        SubsetTarget::SqlDump(dump.clone()),
    )
    .unwrap();
    let script = std::fs::read_to_string(&dump).unwrap();
    assert!(!script.contains("@example.org") && !script.contains("+1 202 555") && !script.contains("Casey Jones"));
    let replay = Connection::open_in_memory().unwrap();
    replay.execute_batch("PRAGMA foreign_keys=ON").unwrap();
    replay.execute_batch(&script).unwrap();
    check_target(&replay);
    assert!(write_subset(extract(&source, request()).unwrap(), SubsetTarget::SqlDump(db.clone())).is_err());
    check_target(&Connection::open(db).unwrap());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn invalid_identifiers_and_required_nulls_fail_closed() {
    let source = fixture();
    let mut bad = request();
    bad.recipe.order_by[0].column = "id; DROP TABLE customers".into();
    assert!(extract(&source, bad).is_err());
    let mut bad = request();
    bad.recipe
        .masks
        .entry("customers".into())
        .or_default()
        .insert("email".into(), CloneMask::Null);
    assert!(extract(&source, bad).is_err());
}

#[test]
fn subset_clone_composite_keys_propagate_masks_and_stop_at_shared_parent() {
    let source = Connection::open_in_memory().unwrap();
    source
        .execute_batch(
            "
        CREATE TABLE people (tenant INTEGER, email TEXT, PRIMARY KEY(email,tenant));
        CREATE TABLE entries (id INTEGER PRIMARY KEY, owner TEXT, account INTEGER, notes TEXT,
            FOREIGN KEY(owner,account) REFERENCES people);
        INSERT INTO people VALUES (1,'user@example.org'),(2,'user@example.org');
        INSERT INTO entries VALUES (1,'user@example.org',2,'sensitive'),(2,'user@example.org',2,'sibling');
    ",
        )
        .unwrap();
    let mut recipe = SubsetCloneRecipe::new("entries", 1);
    recipe
        .masks
        .entry("people".into())
        .or_default()
        .insert("email".into(), CloneMask::Hash);
    recipe
        .masks
        .entry("entries".into())
        .or_default()
        .insert("notes".into(), CloneMask::Null);
    let run = |recipe| {
        extract(
            &source,
            SubsetRequest {
                recipe,
                project_salt: "project".into(),
            },
        )
    };
    let subset = run(recipe.clone()).unwrap();
    assert!(!subset.has_cycles);
    let parent = &subset.tables[0];
    let child = &subset.tables[1];
    assert_eq!(parent.name, "people");
    assert_eq!(parent.rows.len(), 1);
    assert_eq!(child.rows.len(), 1);
    assert_eq!(parent.rows[0].0[0], CellValue::Int64(2));
    assert_eq!(parent.rows[0].0[1], child.rows[0].0[1]);
    assert!(matches!(&child.rows[0].0[1],CellValue::Text(s) if s.len()==64));
    assert_eq!(child.rows[0].0[3], CellValue::Null);
    recipe
        .masks
        .get_mut("entries")
        .unwrap()
        .insert("owner".into(), CloneMask::Keep);
    assert!(run(recipe).is_err());
}

#[test]
fn orphan_rejects_entire_clone_and_leaves_no_output() {
    let source = Connection::open_in_memory().unwrap();
    source
        .execute_batch(
            "
        PRAGMA foreign_keys = OFF;
        CREATE TABLE parent(id INTEGER PRIMARY KEY);
        CREATE TABLE child(parent_id INTEGER NOT NULL REFERENCES parent);
        INSERT INTO child VALUES (99);
    ",
        )
        .unwrap();
    let dir = std::env::temp_dir().join(Uuid::new_v4().to_string());
    std::fs::create_dir(&dir).unwrap();
    for target in [
        SubsetTarget::Sqlite(dir.join("orphan.db")),
        SubsetTarget::SqlDump(dir.join("orphan.sql")),
    ] {
        let subset = extract(
            &source,
            SubsetRequest {
                recipe: SubsetCloneRecipe::new("child", 1),
                project_salt: "fixture".into(),
            },
        )
        .unwrap();
        assert!(matches!(write_subset(subset, target), Err(DbError::Validation(_))));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    }
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn quoted_names_and_bound_values_cannot_change_the_selection() {
    let source = Connection::open_in_memory().unwrap();
    source
        .execute_batch(
            r#"
        CREATE TABLE "odd""name" ("k""ey" TEXT, contact TEXT);
        INSERT INTO "odd""name" VALUES ('safe', 'first@example.org'), ('x'' OR 1=1 --','second@example.org');
    "#,
        )
        .unwrap();
    let mut recipe = SubsetCloneRecipe::new("odd\"name", 5);
    recipe.filters.push(TableFilter {
        column: "k\"ey".into(),
        op: FilterOp::Eq,
        value: CellValue::Text("x' OR 1=1 --".into()),
    });
    let subset = extract(
        &source,
        SubsetRequest {
            recipe,
            project_salt: "project".into(),
        },
    )
    .unwrap();
    let rows = &subset.tables[0].rows;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0[0], CellValue::Text("x' OR 1=1 --".into()));
    assert!(matches!(&rows[0].0[1], CellValue::Text(s) if s.ends_with("@example.invalid")));
}

#[test]
fn rejects_invalid_text_instead_of_merging_distinct_keys() {
    let source = Connection::open_in_memory().unwrap();
    source
        .execute_batch(
            "CREATE TABLE customers (id TEXT PRIMARY KEY);
        INSERT INTO customers VALUES (CAST(X'FF' AS TEXT)), (CAST(X'FE' AS TEXT));",
        )
        .unwrap();
    let mut selection = request();
    selection.recipe = SubsetCloneRecipe::new("customers", 2);
    assert!(matches!(extract(&source, selection), Err(DbError::Validation(message)) if message.contains("UTF-8")));
}
