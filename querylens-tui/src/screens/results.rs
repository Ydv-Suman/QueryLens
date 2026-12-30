// Scrollable results for one query tab.

use crossterm::event::KeyCode;
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, Paragraph};

use querylens_core::db::types::{CellValue, QueryResult};

pub struct ResultsScreen {
    columns: Vec<String>,
    rows: Vec<Vec<String>>,
    col_widths: Vec<u16>,
    selected_row: usize,
    col_offset: usize,
    summary: String,
}

impl ResultsScreen {
    pub fn from_result(result: QueryResult) -> Self {
        let columns: Vec<String> = result.columns.iter().map(|c| c.name.clone()).collect();

        let rows: Vec<Vec<String>> = result
            .rows
            .iter()
            .map(|row| row.iter().map(cell_to_string).collect())
            .collect();

        // Auto-size columns: max of header and first N rows, capped at 30
        let mut col_widths: Vec<u16> = columns.iter().map(|c| c.len() as u16).collect();
        for row in rows.iter().take(100) {
            for (i, cell) in row.iter().enumerate() {
                if i < col_widths.len() {
                    col_widths[i] = col_widths[i].max(cell.len() as u16);
                }
            }
        }
        // Cap each column width
        for w in col_widths.iter_mut() {
            *w = (*w).min(30).max(4);
        }

        Self {
            summary: match result.affected_rows {
                Some(count) if columns.is_empty() => {
                    format!("{count} rows affected, {}ms", result.execution_time_ms)
                }
                _ => format!(
                    "{} rows{}, {}ms",
                    result.row_count,
                    if result.has_more { " shown" } else { "" },
                    result.execution_time_ms
                ),
            },
            columns,
            rows,
            col_widths,
            selected_row: 0,
            col_offset: 0,
        }
    }

    pub fn render(&self, frame: &mut Frame, area: Rect, focused: bool) {
        let title = if self.columns.is_empty() {
            " Results ".to_string()
        } else {
            format!(" Results ({}) ", self.summary)
        };
        let block = Block::default()
            .title(title)
            .borders(Borders::ALL)
            .border_style(Style::default().fg(if focused {
                Color::Blue
            } else {
                Color::DarkGray
            }));
        let inner = block.inner(area);
        frame.render_widget(block, area);

        if self.columns.is_empty() {
            let msg = Paragraph::new(self.summary.as_str()).style(Style::default().fg(Color::Cyan));
            frame.render_widget(msg, inner);
            return;
        }

        let available_height = inner.height as usize;
        if available_height == 0 {
            return;
        }

        // Figure out which columns fit, starting from col_offset
        let visible_cols = self.visible_columns(inner.width);

        // Header line
        let header_spans: Vec<Span> = visible_cols
            .iter()
            .map(|&(ci, w)| {
                let name = self.columns.get(ci).map(|s| s.as_str()).unwrap_or("");
                Span::styled(
                    format!(
                        "{:<width$}",
                        truncate(name, w as usize),
                        width = (w + 1) as usize
                    ),
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                )
            })
            .collect();

        let separator: String = visible_cols
            .iter()
            .map(|&(_, w)| "\u{2500}".repeat((w + 1) as usize))
            .collect::<Vec<_>>()
            .join("");

        // Rows - scroll to keep selected visible
        let data_height = available_height.saturating_sub(2); // header + separator
        let scroll = if self.selected_row >= data_height {
            self.selected_row - data_height + 1
        } else {
            0
        };

        let mut text_lines = vec![
            Line::from(header_spans),
            Line::from(Span::styled(
                separator,
                Style::default().fg(Color::DarkGray),
            )),
        ];

        for (ri, row) in self.rows.iter().enumerate().skip(scroll).take(data_height) {
            let is_selected = ri == self.selected_row;
            let style = if is_selected {
                Style::default().bg(Color::DarkGray).fg(Color::White)
            } else {
                Style::default().fg(Color::Gray)
            };

            let row_spans: Vec<Span> = visible_cols
                .iter()
                .map(|&(ci, w)| {
                    let val = row.get(ci).map(|s| s.as_str()).unwrap_or("");
                    Span::styled(
                        format!(
                            "{:<width$}",
                            truncate(val, w as usize),
                            width = (w + 1) as usize
                        ),
                        style,
                    )
                })
                .collect();
            text_lines.push(Line::from(row_spans));
        }

        frame.render_widget(Paragraph::new(text_lines), inner);
    }

    /// Returns (column_index, display_width) for columns that fit in the available width.
    fn visible_columns(&self, available: u16) -> Vec<(usize, u16)> {
        let mut result = vec![];
        let mut used = 0u16;
        for (i, &w) in self.col_widths.iter().enumerate().skip(self.col_offset) {
            let needed = w + 1; // +1 for spacing
            if used + needed > available && !result.is_empty() {
                break;
            }
            result.push((i, w));
            used += needed;
        }
        result
    }

    pub fn handle_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Up => self.selected_row = self.selected_row.saturating_sub(1),
            KeyCode::Down if self.selected_row + 1 < self.rows.len() => self.selected_row += 1,
            KeyCode::Left => self.col_offset = self.col_offset.saturating_sub(1),
            KeyCode::Right if self.col_offset + 1 < self.columns.len() => self.col_offset += 1,
            _ => {}
        }
    }
}

fn cell_to_string(cell: &CellValue) -> String {
    match cell {
        CellValue::Null => "NULL".to_string(),
        CellValue::Bool(b) => b.to_string(),
        CellValue::Int16(n) => n.to_string(),
        CellValue::Int32(n) => n.to_string(),
        CellValue::Int64(n) => n.to_string(),
        CellValue::Float32(n) => n.to_string(),
        CellValue::Float64(n) => n.to_string(),
        CellValue::Text(s) => s.clone(),
        CellValue::Decimal(s) => s.clone(),
        CellValue::Bytes(b) => format!("[{} bytes]", b.len()),
        CellValue::Json(v) => v.to_string(),
        CellValue::Timestamp(s) | CellValue::Date(s) | CellValue::Time(s) => s.clone(),
        CellValue::Uuid(s) => s.clone(),
        CellValue::Array(arr) => format!("[{} items]", arr.len()),
        CellValue::Other(s) => s.clone(),
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().take(max + 1).count() <= max {
        s.to_string()
    } else if max > 1 {
        format!("{}\u{2026}", s.chars().take(max - 1).collect::<String>())
    } else {
        "\u{2026}".to_string()
    }
}
