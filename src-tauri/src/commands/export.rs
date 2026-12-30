// Export commands — stream query results directly to CSV or JSON files.
// Never loads full dataset into memory.

use tauri::State;
use uuid::Uuid;
use std::sync::Arc;
use std::io::Write;

use querylens_core::db::adapter::QueryOptions;
use querylens_core::db::connection::ConnectionManager;
use querylens_core::db::types::CellValue;
use querylens_core::error::AppError;

fn parse_uuid(s: &str) -> Result<Uuid, AppError> {
    Uuid::parse_str(s).map_err(|e| AppError {
        code: "INVALID_ID".into(),
        message: e.to_string(),
    })
}

fn cell_to_string(cell: &CellValue) -> String {
    match cell {
        CellValue::Null => String::new(),
        CellValue::Bool(v) => v.to_string(),
        CellValue::Int16(v) => v.to_string(),
        CellValue::Int32(v) => v.to_string(),
        CellValue::Int64(v) => v.to_string(),
        CellValue::Float32(v) => v.to_string(),
        CellValue::Float64(v) => v.to_string(),
        CellValue::Text(v) => v.clone(),
        CellValue::Decimal(v) => v.clone(),
        CellValue::Bytes(v) => format!("[{} bytes]", v.len()),
        CellValue::Json(v) => serde_json::to_string(v).unwrap_or_default(),
        CellValue::Timestamp(v) => v.clone(),
        CellValue::Date(v) => v.clone(),
        CellValue::Time(v) => v.clone(),
        CellValue::Uuid(v) => v.clone(),
        CellValue::Array(v) => serde_json::to_string(v).unwrap_or_default(),
        CellValue::Other(v) => v.clone(),
    }
}

fn escape_csv(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

#[tauri::command]
pub async fn export_to_csv(
    manager: State<'_, Arc<ConnectionManager>>,
    connection_id: String,
    query: String,
    file_path: String,
) -> Result<u64, AppError> {
    let id = parse_uuid(&connection_id)?;
    let mut file = std::fs::File::create(&file_path)
        .map_err(|e| AppError { code: "IO_ERROR".into(), message: e.to_string() })?;

    let batch_size = 1000;
    let mut offset = 0;
    let mut total_rows: u64 = 0;
    let mut header_written = false;

    loop {
        let options = QueryOptions {
            batch_size,
            offset,
            timeout_ms: None,
        };

        let result = manager.execute_query(&id, &query, &options).await
            .map_err(AppError::from)?;

        // Write header on first batch
        if !header_written && !result.columns.is_empty() {
            let header: Vec<String> = result.columns.iter().map(|c| escape_csv(&c.name)).collect();
            writeln!(file, "{}", header.join(","))
                .map_err(|e| AppError { code: "IO_ERROR".into(), message: e.to_string() })?;
            header_written = true;
        }

        // Write rows
        for row in &result.rows {
            let cells: Vec<String> = row.iter().map(|c| escape_csv(&cell_to_string(c))).collect();
            writeln!(file, "{}", cells.join(","))
                .map_err(|e| AppError { code: "IO_ERROR".into(), message: e.to_string() })?;
        }

        total_rows += result.row_count as u64;

        if !result.has_more {
            break;
        }
        offset += batch_size;
    }

    Ok(total_rows)
}

#[tauri::command]
pub async fn export_to_json(
    manager: State<'_, Arc<ConnectionManager>>,
    connection_id: String,
    query: String,
    file_path: String,
) -> Result<u64, AppError> {
    let id = parse_uuid(&connection_id)?;
    let mut file = std::fs::File::create(&file_path)
        .map_err(|e| AppError { code: "IO_ERROR".into(), message: e.to_string() })?;

    write!(file, "[")
        .map_err(|e| AppError { code: "IO_ERROR".into(), message: e.to_string() })?;

    let batch_size = 1000;
    let mut offset = 0;
    let mut total_rows: u64 = 0;
    let mut first = true;

    loop {
        let options = QueryOptions {
            batch_size,
            offset,
            timeout_ms: None,
        };

        let result = manager.execute_query(&id, &query, &options).await
            .map_err(AppError::from)?;

        for row in &result.rows {
            if !first {
                write!(file, ",\n")
                    .map_err(|e| AppError { code: "IO_ERROR".into(), message: e.to_string() })?;
            }
            first = false;

            // Build JSON object from columns + row
            let obj: serde_json::Map<String, serde_json::Value> = result
                .columns
                .iter()
                .zip(row.iter())
                .map(|(col, cell)| {
                    let val = match cell {
                        CellValue::Null => serde_json::Value::Null,
                        CellValue::Bool(v) => serde_json::Value::Bool(*v),
                        CellValue::Int16(v) => serde_json::json!(*v),
                        CellValue::Int32(v) => serde_json::json!(*v),
                        CellValue::Int64(v) => serde_json::json!(*v),
                        CellValue::Float32(v) => serde_json::json!(*v),
                        CellValue::Float64(v) => serde_json::json!(*v),
                        CellValue::Json(v) => v.clone(),
                        _ => serde_json::Value::String(cell_to_string(cell)),
                    };
                    (col.name.clone(), val)
                })
                .collect();

            let json_str = serde_json::to_string(&obj)
                .map_err(|e| AppError { code: "IO_ERROR".into(), message: e.to_string() })?;
            write!(file, "{}", json_str)
                .map_err(|e| AppError { code: "IO_ERROR".into(), message: e.to_string() })?;
        }

        total_rows += result.row_count as u64;

        if !result.has_more {
            break;
        }
        offset += batch_size;
    }

    writeln!(file, "\n]")
        .map_err(|e| AppError { code: "IO_ERROR".into(), message: e.to_string() })?;

    Ok(total_rows)
}
