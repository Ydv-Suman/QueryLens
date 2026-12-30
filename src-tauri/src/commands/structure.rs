// Structure inspection commands — column details, indexes, table info.

use tauri::State;
use uuid::Uuid;
use std::sync::Arc;

use querylens_core::db::connection::ConnectionManager;
use querylens_core::db::types::StructureNode;
use querylens_core::error::AppError;

fn parse_uuid(s: &str) -> Result<Uuid, AppError> {
    Uuid::parse_str(s).map_err(|e| AppError {
        code: "INVALID_ID".into(),
        message: e.to_string(),
    })
}

#[tauri::command]
pub async fn get_table_columns(
    manager: State<'_, Arc<ConnectionManager>>,
    connection_id: String,
    schema: Option<String>,
    table: String,
) -> Result<Vec<StructureNode>, AppError> {
    let id = parse_uuid(&connection_id)?;
    // Use adapter to query column info
    let query = match schema {
        Some(s) => format!(
            "SELECT column_name, data_type, is_nullable, \
             CASE WHEN column_name IN (SELECT column_name FROM information_schema.key_column_usage WHERE table_schema = '{}' AND table_name = '{}') THEN 'YES' ELSE 'NO' END as is_primary \
             FROM information_schema.columns WHERE table_schema = '{}' AND table_name = '{}' ORDER BY ordinal_position",
            s.replace('\'', "''"), table.replace('\'', "''"),
            s.replace('\'', "''"), table.replace('\'', "''")
        ),
        None => format!(
            "SELECT column_name, data_type, is_nullable, 'NO' as is_primary \
             FROM information_schema.columns WHERE table_name = '{}' ORDER BY ordinal_position",
            table.replace('\'', "''")
        ),
    };

    let result = manager.execute_query(
        &id,
        &query,
        &querylens_core::db::adapter::QueryOptions { batch_size: 500, offset: 0, timeout_ms: None },
    ).await.map_err(AppError::from)?;

    let columns: Vec<StructureNode> = result.rows.iter().map(|row| {
        let col_name = cell_to_str(&row[0]);
        let data_type = cell_to_str(&row[1]);
        let nullable = cell_to_str(&row[2]) == "YES";
        let is_primary = cell_to_str(&row[3]) == "YES";

        StructureNode::Column {
            name: col_name,
            data_type,
            nullable,
            is_primary,
        }
    }).collect();

    Ok(columns)
}

fn cell_to_str(cell: &querylens_core::db::types::CellValue) -> String {
    match cell {
        querylens_core::db::types::CellValue::Text(s) => s.clone(),
        querylens_core::db::types::CellValue::Null => String::new(),
        other => format!("{:?}", other),
    }
}
