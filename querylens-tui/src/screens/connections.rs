// Connection list screen — lists saved connections, handles new/edit/delete forms.

use crossterm::event::{KeyCode, KeyEvent};
use percent_encoding::{percent_decode_str, utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph};
use url::Url;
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
    url_input: String,
    url_error: bool,
    url_applied: bool,
    options: std::collections::HashMap<String, String>,
    use_tls: bool,
    db_type_idx: usize,
    name: String,
    host: String,
    port: String,
    username: String,
    password: String,
    database: String,
    active_field: usize,
}

const URL: usize = 0;
const TYPE: usize = 1;
const NAME: usize = 2;
const HOST: usize = 3;
const PORT: usize = 4;
const USER: usize = 5;
const PASSWORD: usize = 6;
const DATABASE: usize = 7;
const TLS: usize = 8;
const FIELD_LABELS: &[&str] = &[
    "Connection URL",
    "Type",
    "Name",
    "Host",
    "Port",
    "User",
    "Password",
    "Database",
    "Use TLS",
];
const FIELD_COUNT: usize = FIELD_LABELS.len();

impl FormFields {
    fn new() -> Self {
        Self {
            url_input: String::new(),
            url_error: false,
            url_applied: false,
            options: Default::default(),
            use_tls: false,
            db_type_idx: 0,
            name: String::new(),
            host: "localhost".to_string(),
            port: "5432".to_string(),
            username: String::new(),
            password: String::new(),
            database: String::new(),
            active_field: URL,
        }
    }

    fn from_profile(profile: &ConnectionProfile) -> Self {
        let db_type_idx = DB_TYPES
            .iter()
            .position(|t| *t == profile.db_type)
            .unwrap_or(0);
        Self {
            url_input: String::new(),
            url_error: false,
            url_applied: false,
            options: profile.options.clone(),
            use_tls: profile.use_tls,
            db_type_idx,
            name: profile.name.clone(),
            host: profile.host.clone().unwrap_or_default(),
            port: profile.port.map(|p| p.to_string()).unwrap_or_default(),
            username: profile.username.clone().unwrap_or_default(),
            password: String::new(),
            database: profile.database.clone().unwrap_or_default(),
            active_field: NAME,
        }
    }

    // Consume the URL once. Only the editable fields are used when saving.
    fn apply_url(&mut self) -> Result<(), ()> {
        let raw = self.url_input.trim();
        let raw = raw
            .strip_prefix("psql ")
            .unwrap_or(raw)
            .trim()
            .trim_matches(['\'', '"']);
        if raw.chars().any(char::is_control) || !raw.contains("://") {
            return Err(());
        }
        let url = Url::parse(raw).map_err(|_| ())?;
        let db_type = match url.scheme() {
            "postgres" | "postgresql" => DatabaseType::Postgresql,
            "mysql" => DatabaseType::Mysql,
            "sqlite" => DatabaseType::Sqlite,
            "mongodb" | "mongodb+srv" => DatabaseType::MongoDB,
            "redis" | "rediss" => DatabaseType::Redis,
            "sqlserver" | "mssql" => DatabaseType::SqlServer,
            "clickhouse" => DatabaseType::ClickHouse,
            "http" | "https" | "elasticsearch" => DatabaseType::Elasticsearch,
            "cassandra" => DatabaseType::Cassandra,
            "neo4j" | "neo4j+s" | "bolt" | "bolt+s" => DatabaseType::Neo4j,
            "influxdb" => DatabaseType::InfluxDb,
            "kafka" => DatabaseType::Kafka,
            "cockroachdb" => DatabaseType::CockroachDb,
            "timescaledb" => DatabaseType::TimescaleDb,
            "pgvector" => DatabaseType::PgVector,
            "opensearch" => DatabaseType::OpenSearch,
            "scylladb" => DatabaseType::ScyllaDb,
            _ => return Err(()),
        };
        let decode = |value: &str| {
            percent_decode_str(value)
                .decode_utf8()
                .map(|v| v.into_owned())
                .map_err(|_| ())
        };
        let sqlite = db_type == DatabaseType::Sqlite;
        let host = url.host_str().unwrap_or_default();
        if (!sqlite && host.is_empty()) || url.fragment().is_some() {
            return Err(());
        }
        let path = if sqlite {
            url.path()
        } else {
            url.path().trim_start_matches('/')
        };
        let database = decode(path)?;
        if sqlite && (database.is_empty() || !host.is_empty()) {
            return Err(());
        }
        let username = decode(url.username())?;
        let password = decode(url.password().unwrap_or_default())?;
        if [&username, &database, &password]
            .iter()
            .any(|s| s.chars().any(char::is_control))
        {
            return Err(());
        }
        let tls = matches!(
            url.scheme(),
            "https" | "rediss" | "neo4j+s" | "bolt+s" | "mongodb+srv"
        ) || url.query_pairs().any(|(key, value)| match key.as_ref() {
            "sslmode" | "ssl-mode" => matches!(
                value.as_ref(),
                "require" | "required" | "verify-ca" | "verify-full"
            ),
            "ssl" | "tls" => matches!(value.as_ref(), "true" | "1"),
            _ => false,
        });
        if url.scheme() == "mongodb+srv" && url.port().is_some() {
            return Err(());
        }
        self.options.remove("srv");
        if db_type == DatabaseType::MongoDB {
            self.options.remove("authSource");
            if url.scheme() == "mongodb+srv" {
                self.options.insert("srv".into(), "true".into());
            }
            if let Some((_, source)) = url.query_pairs().find(|(key, _)| key == "authSource") {
                self.options
                    .insert("authSource".into(), source.into_owned());
            }
        }
        self.db_type_idx = DB_TYPES.iter().position(|t| *t == db_type).ok_or(())?;
        self.host = host.to_owned();
        self.port = url
            .port_or_known_default()
            .map_or_else(|| default_port(&db_type), |p| p.to_string());
        if url.scheme() == "mongodb+srv" {
            self.port.clear();
        }
        if self.name.trim().is_empty() {
            self.name = if sqlite {
                database.rsplit('/').next().unwrap_or_default().to_owned()
            } else {
                host.split('.').next().unwrap_or(host).to_owned()
            };
        }
        self.username = username;
        self.password = password;
        self.database = database;
        self.use_tls = tls;
        self.url_applied = true;
        self.url_input = String::new();
        Ok(())
    }

    // Rebuild the preview from editable values, never from the raw secret-bearing URL.
    fn url_preview(&self) -> String {
        const COMPONENT: &AsciiSet = &NON_ALPHANUMERIC
            .remove(b'-')
            .remove(b'_')
            .remove(b'.')
            .remove(b'~');
        let encode = |s: &str| utf8_percent_encode(s, COMPONENT).to_string();
        let db = &DB_TYPES[self.db_type_idx];
        if *db == DatabaseType::Sqlite {
            const PATH: &AsciiSet = &COMPONENT.remove(b'/');
            return format!("sqlite://{}", utf8_percent_encode(&self.database, PATH));
        }
        let scheme = match db {
            DatabaseType::MongoDB if self.port.is_empty() && self.options.contains_key("srv") => {
                "mongodb+srv".into()
            }
            DatabaseType::Redis if self.use_tls => "rediss".into(),
            DatabaseType::Neo4j if self.use_tls => "neo4j+s".into(),
            DatabaseType::SqlServer => "sqlserver".into(),
            _ => db_type_label(db).to_ascii_lowercase(),
        };
        let mut preview = format!("{scheme}://");
        if !self.username.is_empty() || !self.password.is_empty() {
            preview.push_str(&encode(&self.username));
            if !self.password.is_empty() {
                preview.push_str(":********");
            }
            preview.push('@');
        }
        preview.push_str(&self.host);
        if !self.port.is_empty() {
            preview.push(':');
            preview.push_str(&self.port);
        }
        if !self.database.is_empty() {
            preview.push('/');
            preview.push_str(&encode(&self.database));
        }
        let mut params = vec![];
        if *db == DatabaseType::MongoDB {
            if let Some(source) = self.options.get("authSource") {
                params.push(format!("authSource={}", encode(source)));
            }
        }
        if self.use_tls {
            match db {
                DatabaseType::Postgresql
                | DatabaseType::CockroachDb
                | DatabaseType::TimescaleDb
                | DatabaseType::PgVector => params.push("sslmode=require".into()),
                DatabaseType::Mysql => params.push("ssl-mode=required".into()),
                DatabaseType::Redis | DatabaseType::Neo4j => {}
                _ if scheme == "mongodb+srv" => {}
                _ => params.push("tls=true".into()),
            }
        }
        if !params.is_empty() {
            preview.push('?');
            preview.push_str(&params.join("&"));
        }
        preview
    }

    fn active_text_mut(&mut self) -> Option<&mut String> {
        match self.active_field {
            URL => Some(&mut self.url_input),
            NAME => Some(&mut self.name),
            HOST => Some(&mut self.host),
            PORT => Some(&mut self.port),
            USER => Some(&mut self.username),
            PASSWORD => Some(&mut self.password),
            DATABASE => Some(&mut self.database),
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
                ("\u{2190}\u{2192}", "Type/TLS"),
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
        let status = if self.form.url_error {
            "Invalid connection URL. Paste a new URL or clear it with Ctrl+U."
        } else if self.form.active_field == URL && self.is_form() && status.is_empty() {
            "Paste a URL or type one and press Tab. Leave blank for manual entry."
        } else {
            status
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

        let mut y = form_area.y;
        for (i, label) in FIELD_LABELS.iter().enumerate() {
            if y >= form_area.bottom() {
                break;
            }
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
                URL if self.form.url_input.is_empty()
                    && (self.form.url_applied || matches!(self.mode, Mode::EditForm(_))) =>
                {
                    self.form.url_preview()
                }
                URL if self.form.url_input.is_empty() => "(optional)".into(),
                URL => "*".repeat(self.form.url_input.chars().count()),
                TLS => if self.form.use_tls {
                    "< Yes >"
                } else {
                    "< No >"
                }
                .into(),
                TYPE => format!("< {} >", db_type_label(&DB_TYPES[self.form.db_type_idx])),
                NAME => self.form.name.clone(),
                HOST => self.form.host.clone(),
                PORT if self.form.port.is_empty() && self.form.options.contains_key("srv") => {
                    "(DNS SRV)".into()
                }
                PORT => self.form.port.clone(),
                USER => self.form.username.clone(),
                PASSWORD
                    if self.form.password.is_empty() && matches!(self.mode, Mode::EditForm(_)) =>
                {
                    "(blank keeps saved password)".into()
                }
                PASSWORD => "*".repeat(self.form.password.chars().count()),
                DATABASE => self.form.database.clone(),
                _ => String::new(),
            };

            let val_style = if is_active {
                Style::default().fg(Color::White)
            } else {
                Style::default().fg(Color::Gray)
            };

            if i == URL && row.width > 16 {
                let width = row.width - 16;
                let available = form_area
                    .height
                    .saturating_sub(FIELD_COUNT as u16 - 1)
                    .max(1);
                let height = (Span::raw(value.as_str())
                    .width()
                    .div_ceil(width as usize)
                    .max(1)
                    .min(available as usize)) as u16;
                frame.render_widget(Paragraph::new(*label).style(label_style), row);
                let value_area = Rect {
                    x: row.x + 16,
                    width,
                    height,
                    ..row
                };
                frame.render_widget(
                    Paragraph::new(value)
                        .style(val_style)
                        .wrap(ratatui::widgets::Wrap { trim: false }),
                    value_area,
                );
                y += height;
                continue;
            }
            let line = Line::from(vec![
                Span::styled(format!("{:<16}", label), label_style),
                Span::styled(value, val_style),
                if is_active {
                    Span::styled("_", Style::default().fg(Color::Yellow))
                } else {
                    Span::raw("")
                },
            ]);
            frame.render_widget(Paragraph::new(line), row);
            y += 1;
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
                self.form.active_field = PASSWORD;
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

    pub fn is_form(&self) -> bool {
        matches!(self.mode, Mode::NewForm | Mode::EditForm(_))
    }

    pub fn paste(&mut self, text: &str) {
        if !self.is_form() {
            return;
        }
        if self.form.active_field == URL || (self.form.active_field == NAME && text.contains("://"))
        {
            self.form.active_field = URL;
            self.form.url_input = text.trim().to_owned();
            self.finish_url();
        } else if let Some(field) = self.form.active_text_mut() {
            field.extend(text.chars().filter(|c| !c.is_control()));
        }
    }

    fn finish_url(&mut self) {
        self.form.url_error = self.form.apply_url().is_err();
        if !self.form.url_error {
            self.form.active_field = NAME;
        }
    }

    fn handle_form_key(&mut self, key: KeyEvent) -> ConnectionAction {
        match key.code {
            KeyCode::Esc => {
                self.form = FormFields::new();
                self.mode = Mode::List;
                ConnectionAction::None
            }
            KeyCode::Tab | KeyCode::BackTab | KeyCode::Enter
                if self.form.active_field == URL && !self.form.url_input.is_empty() =>
            {
                self.finish_url();
                ConnectionAction::None
            }
            KeyCode::Char('u')
                if key
                    .modifiers
                    .contains(crossterm::event::KeyModifiers::CONTROL) =>
            {
                if let Some(field) = self.form.active_text_mut() {
                    field.clear();
                }
                self.form.url_error = false;
                ConnectionAction::None
            }
            KeyCode::Left | KeyCode::Right | KeyCode::Char(' ')
                if self.form.active_field == TLS =>
            {
                self.form.use_tls = !self.form.use_tls;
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
            KeyCode::Left if self.form.active_field == TYPE => {
                if self.form.db_type_idx == 0 {
                    self.form.db_type_idx = DB_TYPES.len() - 1;
                } else {
                    self.form.db_type_idx -= 1;
                }
                // Update default port when type changes
                self.form.port = default_port(&DB_TYPES[self.form.db_type_idx]);
                ConnectionAction::None
            }
            KeyCode::Right if self.form.active_field == TYPE => {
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
                    self.form.url_error = false;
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
        let mut options = self.form.options.clone();
        if db_type != DatabaseType::MongoDB || !self.form.port.is_empty() {
            options.remove("srv");
        }
        let profile = ConnectionProfile {
            id: existing.map_or_else(Uuid::new_v4, |p| p.id),
            name: self.form.name.trim().to_string(),
            db_type,
            host: Some(self.form.host.clone()).filter(|s| !s.is_empty()),
            port: self.form.port.parse().ok(),
            username: Some(self.form.username.clone()).filter(|s| !s.is_empty()),
            database: Some(self.form.database.clone()).filter(|s| !s.is_empty()),
            use_tls: self.form.use_tls,
            read_only: existing.is_some_and(|p| p.read_only),
            timeout_ms: existing.map_or(10_000, |p| p.timeout_ms),
            options,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyModifiers;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn new_form() -> ConnectionsScreen {
        let mut screen = ConnectionsScreen::new(vec![]);
        screen.handle_key(key(KeyCode::Char('n')));
        screen
    }

    #[test]
    fn paste_fills_fields_and_manual_overrides_are_saved() {
        let mut screen = new_form();
        screen.paste("psql 'postgresql://dev%40team:p%40ss%23word@notes.example.org:6432/my%20db?sslmode=require'\n");
        assert_eq!(screen.form.name, "notes");
        assert_eq!(screen.form.host, "notes.example.org");
        assert_eq!(screen.form.port, "6432");
        assert_eq!(screen.form.username, "dev@team");
        assert_eq!(screen.form.database, "my db");
        assert!(screen.form.use_tls);
        assert!(screen.form.url_input.is_empty());
        let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(90, 25)).unwrap();
        terminal.draw(|frame| screen.render(frame, "")).unwrap();
        let text: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect();
        assert!(text.contains("Connection URL"));
        assert!(text.contains("postgresql://dev%40team:********@notes.example.org:6432"));
        assert!(text
            .split(|c: char| c.is_whitespace() || c == '│')
            .collect::<String>()
            .contains("my%20db?sslmode=require"));
        assert!(!text.contains("(applied)"));
        assert!(!text.contains("p@ss") && !text.contains("p%40ss"));
        screen.handle_key(key(KeyCode::Char('2')));
        screen.handle_key(key(KeyCode::Tab));
        screen.handle_key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
        screen.paste("replacement.example.org");
        assert!(screen
            .form
            .url_preview()
            .contains("@replacement.example.org:6432"));
        let ConnectionAction::Save(profile, password) = screen.handle_key(key(KeyCode::Enter))
        else {
            panic!()
        };
        assert_eq!(profile.name, "notes2");
        assert_eq!(profile.host.as_deref(), Some("replacement.example.org"));
        assert_eq!(password.as_deref(), Some("p@ss#word"));
        assert!(profile.use_tls);
    }

    #[test]
    fn typed_url_applies_on_tab_and_tls_can_be_changed() {
        let mut screen = new_form();
        for c in "rediss://:secret@cache.example/2".chars() {
            screen.handle_key(key(KeyCode::Char(c)));
        }
        screen.handle_key(key(KeyCode::Tab));
        assert_eq!(DB_TYPES[screen.form.db_type_idx], DatabaseType::Redis);
        assert_eq!(screen.form.port, "6379");
        assert!(screen.form.use_tls);
        screen.form.active_field = TLS;
        screen.handle_key(key(KeyCode::Left));
        assert!(!screen.form.use_tls);
    }

    #[test]
    fn bad_url_does_not_overwrite_or_submit_a_profile() {
        let mut screen = new_form();
        screen.paste("mysql://user:secret@db.example/notes");
        screen.paste("mysql://bad:port");
        assert!(screen.form.url_error);
        assert_eq!(screen.form.host, "db.example");
        assert!(matches!(
            screen.handle_key(key(KeyCode::Enter)),
            ConnectionAction::None
        ));
        screen.paste("mongodb+srv://cluster.example/data?authSource=admin");
        assert!(!screen.form.url_error);
        let ConnectionAction::Save(profile, password) = screen.handle_key(key(KeyCode::Enter))
        else {
            panic!()
        };
        assert_eq!(profile.db_type, DatabaseType::MongoDB);
        assert_eq!(profile.options["srv"], "true");
        assert_eq!(profile.options["authSource"], "admin");
        assert!(profile.port.is_none() && password.is_none());
    }
}
