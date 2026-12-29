use super::*;

#[test]
fn humanize_operation_formats_pascal_case_and_acronyms() {
    assert_eq!(humanize_operation("ExecuteDdl"), "Execute DDL");
    assert_eq!(humanize_operation("ListConnections"), "List connections");
    assert_eq!(humanize_operation("LoadTableDdl"), "Load table DDL");
    assert_eq!(humanize_operation("RequestSqlPrediction"), "Request SQL prediction");
    assert_eq!(humanize_operation("ListFdwInventory"), "List FDW inventory");
    assert_eq!(humanize_operation("ListTableRls"), "List table RLS");
    assert_eq!(humanize_operation("SetPgSettingSession"), "Set PG setting session");
    assert_eq!(humanize_operation("Already readable"), "Already readable");
}
