use super::super::*;
use super::translate_map::ui_cell_to_domain_typed;

pub(super) fn map_update_mutation(mutation: UiTableMutation) -> Option<db_pro_core::application::TableDataMutation> {
    let UiTableMutation::Update {
        columns,
        data_types,
        values,
        original_values,
        pk_columns,
        pk_values,
        pk_data_types,
    } = mutation
    else {
        return None;
    };

    if columns.len() != data_types.len() || columns.len() != values.len() || columns.len() != original_values.len() {
        return None;
    }
    let original_values = original_values
        .into_iter()
        .zip(data_types.iter())
        .map(|(value, data_type)| ui_cell_to_domain_typed(value, data_type))
        .collect::<Option<Vec<_>>>()?;
    let values = values
        .into_iter()
        .zip(data_types.iter())
        .map(|(value, data_type)| ui_cell_to_domain_typed(value, data_type))
        .collect::<Option<Vec<_>>>()?;
    Some(db_pro_core::application::TableDataMutation::Update {
        columns,
        data_types,
        values,
        original_values,
        pk_columns,
        pk_values: super::translate_cmd::map_typed_cells(pk_values, &pk_data_types)?,
    })
}
