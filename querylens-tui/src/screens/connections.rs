// Connection list screen — lists saved connections, handles new/edit/delete forms.

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph};
use uuid::Uuid;

use querylens_core::db::types::DatabaseType;
use querylens_core::state::models::ConnectionProfile;

use crate::app::ConnectionAction;
use crate::widgets::shortcuts::render_shortcuts;

const DB_TYPES: &[DatabaseType] = &[
    DatabaseType::Postgresql,
    DatabaseType::Mysql,
    DatabaseType::Sqlite,
    DatabaseType::MongoDB,
    DatabaseType::Redis,
    DatabaseType::SqlServer,
    DatabaseType::ClickHouse,
    DatabaseType::Elasticsearch,
    DatabaseType::Cassandra,
    DatabaseType::Neo4j,
    DatabaseType::InfluxDb,
    DatabaseType::Kafka,
    DatabaseType::CockroachDb,
    DatabaseType::TimescaleDb,
    DatabaseType::PgVector,
    DatabaseType::OpenSearch,
    DatabaseType::ScyllaDb,
];

#[derive(Debug, Clone, PartialEq)]
pub enum Mode {
    List,
    NewForm,
    EditForm(usize),
    ConfirmDelete(usize),
}

/// Fields for the connection form.
struct FormFields {
    db_type_idx: usize,
    name: String,
    host: String,
    port: String,
    username: String,
    password: String,
    database: String,
    active_field: usize,
}

const FIELD_COUNT: usize = 7;
const FIELD_LABELS: &[&str] = &[
    "Type", "Name", "Host", "Port", "User", "Password", "Database",
];

impl FormFields {
    fn new() -> Self {
        Self {
            db_type_idx: 0,
            name: String::new(),
            host: "localhost".to_string(),
            port: "5432".to_string(),
            username: String::new(),
            password: String::new(),
            database: String::new(),
            active_field: 1,
        }
    }

    fn from_profile(profile: &ConnectionProfile) -> Self {
        let db_type_idx = DB_TYPES
            .iter()
            .position(|t| *t == profile.db_type)
            .unwrap_or(0);
        Self {
            db_type_idx,
            name: profile.name.clone(),
            host: profile.host.clone().unwrap_or_default(),
            port: profile.port.map(|p| p.to_string()).unwrap_or_default(),
            username: profile.username.clone().unwrap_or_default(),
            password: String::new(),
            database: profile.database.clone().unwrap_or_default(),
            active_field: 1,
        }
    }

    fn active_text_mut(&mut self) -> Option<&mut String> {
        match self.active_field {
            1 => Some(&mut self.name),
            2 => Some(&mut self.host),
            3 => Some(&mut self.port),
            4 => Some(&mut self.username),
            5 => Some(&mut self.password),
            6 => Some(&mut self.database),
            _ => None,
        }
    }
}

pub struct ConnectionsScreen {
    pub profiles: Vec<ConnectionProfile>,
    pub mode: Mode,
    list_state: ListState,
    form: FormFields,
}

impl ConnectionsScreen {
    pub fn new(profiles: Vec<ConnectionProfile>) -> Self {
        let mut list_state = ListState::default();
        if !profiles.is_empty() {
            list_state.select(Some(0));
        }
        Self {
            profiles,
            mode: Mode::List,
            list_state,
            form: FormFields::new(),
        }
    }

    pub fn render(&mut self, frame: &mut Frame, status: &str) {
        let size = frame.area();

        // Split into main area + shortcuts bar (3 lines for bar)
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(1), Constraint::Length(3)])
            .split(size);

        let main_area = chunks[0];
        let bar_area = chunks[1];

        // Main block
        let block = Block::default()
            .title(" QueryLens ")
            .title_alignment(Alignment::Center)
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Blue));
        let inner = block.inner(main_area);
        frame.render_widget(block, main_area);

        match &self.mode {
            Mode::List | Mode::ConfirmDelete(_) => {
                self.render_list(frame, inner);
                if let Mode::ConfirmDelete(idx) = self.mode {
                    self.render_delete_confirm(frame, inner, idx);
                }
            }
            Mode::NewForm | Mode::EditForm(_) => {
                self.render_form(frame, inner);
            }
        }

        // Shortcuts bar
        let bindings = match &self.mode {
            Mode::List => vec![
                ("\u{2191}\u{2193}", "Navigate"),
                ("Enter", "Connect"),
                ("n", "New"),
                ("e", "Edit"),
                ("d", "Delete"),
                ("q", "Quit"),
            ],
            Mode::NewForm | Mode::EditForm(_) => vec![
                ("Tab", "Next Field"),
                ("\u{2190}\u{2192}", "Change Type"),
                (
                    "Enter",
                    if matches!(self.mode, Mode::EditForm(_)) {
                        "Save & Connect"
                    } else {
                        "Save"
                    },
                ),
                ("Esc", "Cancel"),
            ],
            Mode::ConfirmDelete(_) => vec![("y", "Confirm Delete"), ("n/Esc", "Cancel")],
        };
        render_shortcuts(frame, bar_area, &bindings, status);
    }

    fn render_list(&mut self, frame: &mut Frame, area: Rect) {
        if self.profiles.is_empty() {
            let msg = Paragraph::new("\n  No saved connections.\n\n  Press 'n' to add one.")
                .style(Style::default().fg(Color::Gray));
            frame.render_widget(msg, area);
            return;
        }

        let header = Line::from(vec![Span::styled(
            "  SAVED CONNECTIONS",
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        )]);

        // Column header
        let col_header = Line::from(vec![
            Span::styled("    ", Style::default()),
            Span::styled(
                format!("{:<20}", "NAME"),
                Style::default().fg(Color::DarkGray),
            ),
            Span::styled(
                format!("{:<16}", "TYPE"),
                Style::default().fg(Color::DarkGray),
            ),
            Span::styled("HOST", Style::default().fg(Color::DarkGray)),
        ]);

        let items: Vec<ListItem> = self
            .profiles
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let selected = self.list_state.selected() == Some(i);
                let marker = if selected { "\u{25b6} " } else { "  " };
                let db_label = db_type_label(&p.db_type);
                let host = p.host.as_deref().unwrap_or("");
                let port_str = p.port.map(|p| format!(":{}", p)).unwrap_or_default();

                let (marker_style, name_style, type_style, host_style) = if selected {
                    (
                        Style::default()
                            .fg(Color::Yellow)
                            .add_modifier(Modifier::BOLD),
                        Style::default()
                            .fg(Color::White)
                            .add_modifier(Modifier::BOLD),
                        Style::default()
                            .fg(Color::Cyan)
                            .add_modifier(Modifier::BOLD),
                        Style::default()
                            .fg(Color::Gray)
                            .add_modifier(Modifier::BOLD),
                    )
                } else {
                    (
                        Style::default().fg(Color::DarkGray),
                        Style::default().fg(Color::White),
                        Style::default().fg(Color::Cyan),
                        Style::default().fg(Color::DarkGray),
                    )
                };

                let line = Line::from(vec![
                    Span::styled(marker, marker_style),
                    Span::styled(format!("{:<20}", p.name), name_style),
                    Span::styled(format!("{:<16}", db_label), type_style),
                    Span::styled(format!("{}{}", host, port_str), host_style),
                ]);
                ListItem::new(line)
            })
            .collect();

        let header_p = Paragraph::new(vec![header, Line::raw(""), col_header]);
        let header_area = Rect { height: 3, ..area };
        frame.render_widget(header_p, header_area);

        let list_area = Rect {
            y: area.y + 3,
            height: area.height.saturating_sub(3),
            ..area
        };

        let list = List::new(items).highlight_style(Style::default().bg(Color::Rgb(40, 40, 60)));
        frame.render_stateful_widget(list, list_area, &mut self.list_state);
    }

    fn render_form(&self, frame: &mut Frame, area: Rect) {
        let title = match &self.mode {
            Mode::NewForm => "New Connection",
            Mode::EditForm(_) => "Edit Connection",
            _ => "",
        };
        let header = Paragraph::new(format!("  {}", title)).style(
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        );
        frame.render_widget(header, Rect { height: 2, ..area });

        let form_area = Rect {
            y: area.y + 2,
            height: area.height.saturating_sub(2),
            ..area
        };

        for (i, label) in FIELD_LABELS.iter().enumerate() {
            if i as u16 >= form_area.height {
                break;
            }
            let y = form_area.y + i as u16;
            let row = Rect {
                x: form_area.x + 2,
                y,
                width: form_area.width.saturating_sub(4),
                height: 1,
            };

            let is_active = i == self.form.active_field;
            let label_style = if is_active {
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::DarkGray)
            };

            let value = match i {
                0 => format!("< {} >", db_type_label(&DB_TYPES[self.form.db_type_idx])),
                1 => self.form.name.clone(),
                2 => self.form.host.clone(),
                3 => self.form.port.clone(),
                4 => self.form.username.clone(),
                5 if self.form.password.is_empty() && matches!(self.mode, Mode::EditForm(_)) => {
                    "(blank keeps saved password)".into()
                }
                5 => "*".repeat(self.form.password.chars().count()),
                6 => self.form.database.clone(),
                _ => String::new(),
            };

            let val_style = if is_active {
                Style::default().fg(Color::White)
            } else {
                Style::default().fg(Color::Gray)
            };

            let line = Line::from(vec![
                Span::styled(format!("{:<10}", label), label_style),
                Span::styled(value, val_style),
                if is_active {
                    Span::styled("_", Style::default().fg(Color::Yellow))
                } else {
                    Span::raw("")
                },
            ]);
            frame.render_widget(Paragraph::new(line), row);
        }
    }

    fn render_delete_confirm(&self, frame: &mut Frame, area: Rect, idx: usize) {
        let name = self
            .profiles
            .get(idx)
            .map(|p| p.name.as_str())
            .unwrap_or("?");
        let popup_w = 40u16.min(area.width.saturating_sub(4));
        let popup_h = 5u16;
        let x = area.x + (area.width.saturating_sub(popup_w)) / 2;
        let y = area.y + (area.height.saturating_sub(popup_h)) / 2;
        let popup_area = Rect::new(x, y, popup_w, popup_h);

        frame.render_widget(Clear, popup_area);
        let block = Block::default()
            .title(" Confirm Delete ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Red));
        let inner = block.inner(popup_area);
        frame.render_widget(block, popup_area);

        let msg = Paragraph::new(format!("Delete '{}'?\n(y)es / (n)o", name))
            .alignment(Alignment::Center);
        frame.render_widget(msg, inner);
    }

    pub fn edit_profile(&mut self, idx: usize, focus_password: bool) {
        if let Some(profile) = self.profiles.get(idx) {
            self.form = FormFields::from_profile(profile);
            if focus_password {
                self.form.active_field = 5;
            }
            self.mode = Mode::EditForm(idx);
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> ConnectionAction {
        match &self.mode {
            Mode::List => self.handle_list_key(key),
            Mode::ConfirmDelete(idx) => {
                let idx = *idx;
                self.handle_confirm_delete_key(key, idx)
            }
            Mode::NewForm | Mode::EditForm(_) => self.handle_form_key(key),
        }
    }

    fn handle_list_key(&mut self, key: KeyEvent) -> ConnectionAction {
        match key.code {
            KeyCode::Char('q') => ConnectionAction::Quit,
            KeyCode::Up => {
                self.move_selection(-1);
                ConnectionAction::None
            }
            KeyCode::Down => {
                self.move_selection(1);
                ConnectionAction::None
            }
            KeyCode::Enter => {
                if let Some(idx) = self.list_state.selected() {
                    ConnectionAction::Connect(idx)
                } else {
                    ConnectionAction::None
                }
            }
            KeyCode::Char('n') => {
                self.form = FormFields::new();
                self.mode = Mode::NewForm;
                ConnectionAction::None
            }
            KeyCode::Char('e') => {
                if let Some(idx) = self.list_state.selected() {
                    self.edit_profile(idx, false);
                }
                ConnectionAction::None
            }
            KeyCode::Char('d') => {
                if let Some(idx) = self.list_state.selected() {
                    self.mode = Mode::ConfirmDelete(idx);
                }
                ConnectionAction::None
            }
            _ => ConnectionAction::None,
        }
    }

    fn handle_confirm_delete_key(&mut self, key: KeyEvent, idx: usize) -> ConnectionAction {
        match key.code {
            KeyCode::Char('y') => {
                self.mode = Mode::List;
                ConnectionAction::Delete(idx)
            }
            KeyCode::Char('n') | KeyCode::Esc => {
                self.mode = Mode::List;
                ConnectionAction::None
            }
            _ => ConnectionAction::None,
        }
    }

    fn handle_form_key(&mut self, key: KeyEvent) -> ConnectionAction {
        match key.code {
            KeyCode::Esc => {
                self.form = FormFields::new();
                self.mode = Mode::List;
                ConnectionAction::None
            }
            KeyCode::Tab => {
                self.form.active_field = (self.form.active_field + 1) % FIELD_COUNT;
                ConnectionAction::None
            }
            KeyCode::BackTab => {
                self.form.active_field = if self.form.active_field == 0 {
                    FIELD_COUNT - 1
                } else {
                    self.form.active_field - 1
                };
                ConnectionAction::None
            }
            KeyCode::Left if self.form.active_field == 0 => {
                if self.form.db_type_idx == 0 {
                    self.form.db_type_idx = DB_TYPES.len() - 1;
                } else {
                    self.form.db_type_idx -= 1;
                }
                // Update default port when type changes
                self.form.port = default_port(&DB_TYPES[self.form.db_type_idx]);
                ConnectionAction::None
            }
            KeyCode::Right if self.form.active_field == 0 => {
                self.form.db_type_idx = (self.form.db_type_idx + 1) % DB_TYPES.len();
                self.form.port = default_port(&DB_TYPES[self.form.db_type_idx]);
                ConnectionAction::None
            }
            KeyCode::Char(c) => {
                if let Some(field) = self.form.active_text_mut() {
                    field.push(c);
                }
                ConnectionAction::None
            }
            KeyCode::Backspace => {
                if let Some(field) = self.form.active_text_mut() {
                    field.pop();
                }
                ConnectionAction::None
            }
            KeyCode::Enter => self.build_and_save_profile(),
            _ => ConnectionAction::None,
        }
    }

    fn build_and_save_profile(&mut self) -> ConnectionAction {
        if self.form.name.trim().is_empty() {
            return ConnectionAction::None;
        }

        let now = chrono::Utc::now().to_rfc3339();
        let db_type = DB_TYPES[self.form.db_type_idx].clone();

        let existing = match self.mode {
            Mode::EditForm(idx) => self.profiles.get(idx),
            _ => None,
        };
        let profile = ConnectionProfile {
            id: existing.map_or_else(Uuid::new_v4, |p| p.id),
            name: self.form.name.trim().to_string(),
            db_type,
            host: Some(self.form.host.clone()).filter(|s| !s.is_empty()),
            port: self.form.port.parse().ok(),
            username: Some(self.form.username.clone()).filter(|s| !s.is_empty()),
            database: Some(self.form.database.clone()).filter(|s| !s.is_empty()),
            use_tls: existing.is_some_and(|p| p.use_tls),
            read_only: existing.is_some_and(|p| p.read_only),
            timeout_ms: existing.map_or(10_000, |p| p.timeout_ms),
            options: existing.map(|p| p.options.clone()).unwrap_or_default(),
            created_at: existing.map_or_else(|| now.clone(), |p| p.created_at.clone()),
            updated_at: now,
        };
        let password =
            (!self.form.password.is_empty()).then(|| std::mem::take(&mut self.form.password));
        ConnectionAction::Save(profile, password)
    }

    fn move_selection(&mut self, delta: i32) {
        if self.profiles.is_empty() {
            return;
        }
        let len = self.profiles.len() as i32;
        let current = self.list_state.selected().unwrap_or(0) as i32;
        let next = (current + delta).rem_euclid(len) as usize;
        self.list_state.select(Some(next));
    }
}

fn db_type_label(dt: &DatabaseType) -> &'static str {
    match dt {
        DatabaseType::Postgresql => "PostgreSQL",
        DatabaseType::Mysql => "MySQL",
        DatabaseType::Sqlite => "SQLite",
        DatabaseType::SqlServer => "SQL Server",
        DatabaseType::CockroachDb => "CockroachDB",
        DatabaseType::ClickHouse => "ClickHouse",
        DatabaseType::MongoDB => "MongoDB",
        DatabaseType::Redis => "Redis",
        DatabaseType::Elasticsearch => "Elasticsearch",
        DatabaseType::OpenSearch => "OpenSearch",
        DatabaseType::Cassandra => "Cassandra",
        DatabaseType::ScyllaDb => "ScyllaDB",
        DatabaseType::Neo4j => "Neo4j",
        DatabaseType::PgVector => "pgvector",
        DatabaseType::InfluxDb => "InfluxDB",
        DatabaseType::TimescaleDb => "TimescaleDB",
        DatabaseType::Kafka => "Kafka",
    }
}

fn default_port(dt: &DatabaseType) -> String {
    match dt {
        DatabaseType::Postgresql
        | DatabaseType::CockroachDb
        | DatabaseType::TimescaleDb
        | DatabaseType::PgVector => "5432".into(),
        DatabaseType::Mysql => "3306".into(),
        DatabaseType::Sqlite => String::new(),
        DatabaseType::SqlServer => "1433".into(),
        DatabaseType::ClickHouse => "8123".into(),
        DatabaseType::MongoDB => "27017".into(),
        DatabaseType::Redis => "6379".into(),
        DatabaseType::Elasticsearch | DatabaseType::OpenSearch => "9200".into(),
        DatabaseType::Cassandra | DatabaseType::ScyllaDb => "9042".into(),
        DatabaseType::Neo4j => "7687".into(),
        DatabaseType::InfluxDb => "8086".into(),
        DatabaseType::Kafka => "9092".into(),
    }
}
