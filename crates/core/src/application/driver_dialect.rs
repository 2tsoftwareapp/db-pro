use crate::domain::connection::DriverType;
use crate::ports::SqlDialect;

/// Quoting and placeholders for the connection the user is actually on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DriverDialect {
    driver: DriverType,
}

impl DriverDialect {
    pub(crate) fn new(driver: DriverType) -> Self {
        Self { driver }
    }

    pub fn from_name(driver: &str) -> Self {
        Self::new(driver_type_from_name(driver))
    }
}

pub fn driver_type_from_name(driver: &str) -> DriverType {
    DriverType::from_name(driver).unwrap_or(DriverType::Postgres)
}

impl SqlDialect for DriverDialect {
    fn placeholder(&self, index: usize) -> String {
        match self.driver {
            DriverType::Postgres => format!("${index}"),
            DriverType::SqlServer => format!("@p{index}"),
            DriverType::Oracle => format!(":{index}"),
            DriverType::Mysql | DriverType::SQLite | DriverType::MongoDb | DriverType::DuckDb => "?".to_owned(),
        }
    }

    fn quote_identifier(&self, name: &str) -> String {
        match self.driver {
            DriverType::Mysql => format!("`{}`", name.replace('`', "``")),
            DriverType::SqlServer => format!("[{}]", name.replace(']', "]]")),
            DriverType::Oracle => format!("\"{}\"", name.replace('"', "\"\"")),
            DriverType::Postgres | DriverType::SQLite | DriverType::MongoDb | DriverType::DuckDb => {
                format!("\"{}\"", name.replace('"', "\"\""))
            }
        }
    }

    fn text_like(&self, column: &str, placeholder: &str) -> String {
        match self.driver {
            DriverType::Mysql => format!("CAST({column} AS CHAR) LIKE {placeholder} ESCAPE '\\\\'"),
            DriverType::SqlServer => format!("CAST({column} AS NVARCHAR(MAX)) LIKE {placeholder} ESCAPE '\\'"),
            DriverType::Postgres | DriverType::SQLite | DriverType::MongoDb | DriverType::DuckDb => {
                format!("CAST({column} AS TEXT) LIKE {placeholder} ESCAPE '\\'")
            }
            DriverType::Oracle => format!("TO_CHAR({column}) LIKE {placeholder} ESCAPE '\\'"),
        }
    }
}
