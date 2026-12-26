//! Pure model for the routines browser: search and kind filtering over the connection's
//! functions and procedures.

use db_pro_protocol::UiFunctionSummary;

use super::routine_run_model::is_routine_procedure;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum RoutineKindFilter {
    #[default]
    All,
    Functions,
    Procedures,
}

impl RoutineKindFilter {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Functions => "Functions",
            Self::Procedures => "Procedures",
        }
    }

    fn matches(self, procedure: bool) -> bool {
        match self {
            Self::All => true,
            Self::Functions => !procedure,
            Self::Procedures => procedure,
        }
    }
}

pub(super) const ROUTINE_KIND_FILTERS: [RoutineKindFilter; 3] = [
    RoutineKindFilter::All,
    RoutineKindFilter::Functions,
    RoutineKindFilter::Procedures,
];

/// Routines matching `query` (name or schema, case-insensitive substring), `schema` and `kind`,
/// sorted by schema then name so overloads of the same routine stay together.
pub(super) fn filtered_routines<'a>(
    routines: &'a [UiFunctionSummary],
    query: &str,
    schema: Option<&str>,
    kind: RoutineKindFilter,
) -> Vec<&'a UiFunctionSummary> {
    let query = query.trim().to_ascii_lowercase();
    let mut matches: Vec<&UiFunctionSummary> = routines
        .iter()
        .filter(|routine| schema.is_none_or(|schema| routine.schema == schema))
        .filter(|routine| kind.matches(is_routine_procedure(routine)))
        .filter(|routine| {
            query.is_empty()
                || routine.name.to_ascii_lowercase().contains(&query)
                || routine.schema.to_ascii_lowercase().contains(&query)
        })
        .collect();
    // Tie-break on identity_arguments so two overloads of the same routine sort
    // deterministically rather than depending on catalog row order.
    matches.sort_by(|a, b| {
        a.schema
            .cmp(&b.schema)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.identity_arguments.cmp(&b.identity_arguments))
    });
    matches
}

/// Every schema with at least one routine, sorted and de-duplicated, for the schema filter.
pub(super) fn routine_schemas(routines: &[UiFunctionSummary]) -> Vec<String> {
    let mut schemas: Vec<String> = routines.iter().map(|routine| routine.schema.clone()).collect();
    schemas.sort();
    schemas.dedup();
    schemas
}

#[cfg(test)]
#[path = "tests/routines_browser_model_tests.rs"]
mod tests;
