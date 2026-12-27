use super::*;

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("db-pro-export-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&path).expect("temp folder");
        Self(path)
    }

    fn names(&self) -> Vec<String> {
        fs::read_dir(&self.0)
            .expect("folder is readable")
            .map(|entry| entry.expect("entry").file_name().to_string_lossy().into_owned())
            .collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_file_appears_only_when_published() {
    let folder = Folder::new();
    let path = folder.0.join("rows.csv");
    let mut file = ExportFile::create(&path, false).expect("create");
    file.write_all(b"id\n1\n").expect("write");
    assert!(!path.exists());
    assert_eq!(file.publish().expect("publish"), 5);
    assert_eq!(fs::read(&path).expect("read"), b"id\n1\n");
    assert_eq!(folder.names(), ["rows.csv"]);
}

#[test]
fn an_abandoned_export_keeps_the_old_file_and_leaves_nothing_behind() {
    let folder = Folder::new();
    let path = folder.0.join("rows.csv");
    fs::write(&path, "old").expect("old file");
    let mut file = ExportFile::create(&path, true).expect("create");
    file.write_all(b"new").expect("write");
    drop(file);
    assert_eq!(fs::read(&path).expect("read"), b"old");
    assert_eq!(folder.names(), ["rows.csv"]);
}

#[test]
fn an_existing_file_needs_consent_to_be_replaced() {
    let folder = Folder::new();
    let path = folder.0.join("rows.csv");
    let late = ExportFile::create(&path, false).expect("create");
    fs::write(&path, "old").expect("old file");
    assert!(ExportFile::create(&path, false).is_err());
    assert!(late.publish().is_err(), "a file that appeared meanwhile is kept");
    assert_eq!(fs::read(&path).expect("read"), b"old");
    ExportFile::create(&path, true)
        .expect("create")
        .publish()
        .expect("publish");
    assert_eq!(fs::read(&path).expect("read"), b"");
}

#[test]
fn a_folder_is_not_a_destination() {
    let folder = Folder::new();
    assert!(ExportFile::create(&folder.0, true).is_err());
    assert!(ExportFile::create(&folder.0.join("missing/rows.csv"), false).is_err());
}

#[test]
fn rows_in_memory_become_a_file_with_the_chosen_options() {
    use crate::application::result_export::ExportFormat;
    use crate::domain::connection::DriverType;

    let path = std::env::temp_dir().join(format!("dbpro-rows-{}.csv", uuid::Uuid::new_v4().simple()));
    let columns = [ExportColumn {
        name: "id",
        data_type: "int8",
        nullable: false,
    }];
    let settings = ExportSettings::new(ExportFormat::Csv, "orders", DriverType::Postgres);
    let rows = || ["1", "2"].map(|id| vec![ExportCell::Number(id)]);
    let summary = write_rows_to_file(&path, false, &columns, rows(), settings.clone()).expect("export");
    assert_eq!((summary.rows, summary.bytes), (2, 7));
    assert_eq!(std::fs::read_to_string(&path).expect("file"), "id\n1\n2\n");
    assert!(write_rows_to_file(&path, false, &columns, rows(), settings).is_err());
    std::fs::remove_file(&path).expect("clean up");
}

#[test]
fn publishing_with_replace_overwrites_the_existing_file() {
    let destination = std::env::temp_dir().join(format!("db-pro-replace-{}.csv", uuid::Uuid::new_v4()));
    std::fs::write(&destination, "old content").expect("existing file");

    let mut file = ExportFile::create(&destination, true).expect("creates");
    std::io::Write::write_all(&mut file, b"new").expect("writes");
    file.publish().expect("publishes");

    assert_eq!(std::fs::read_to_string(&destination).expect("reads"), "new");
    std::fs::remove_file(destination).expect("cleanup");
}
