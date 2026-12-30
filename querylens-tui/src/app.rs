// App state machine — owns all screens, routes input, and manages screen transitions.

use crossterm::event::KeyEvent;
use ratatui::Frame;
use std::path::PathBuf;
use uuid::Uuid;

use querylens_core::db::connection::ConnectionManager;
use querylens_core::db::types::DatabaseType;
use querylens_core::error::AppError;
use querylens_core::state::app_state::AppState;
use querylens_core::state::keychain;
use querylens_core::state::models::{ConnectionProfile, QueryHistoryEntry, SavedQuery};

use crate::screens::connections::ConnectionsScreen;
use crate::screens::workspace::WorkspaceScreen;

/// Which screen is currently active.
#[derive(Debug, Clone, PartialEq)]
pub enum Screen {
    Connections,
    Workspace,
}

/// Shared state available to all screens.
pub struct App {
    pub screen: Screen,
    pub app_state: Option<AppState>,
    pub conn_mgr: ConnectionManager,
    pub profiles: Vec<ConnectionProfile>,
    pub connections: ConnectionsScreen,
    pub workspace: WorkspaceScreen,
    pub active_connection_id: Option<Uuid>,
    pub active_profile: Option<ConnectionProfile>,
    pub status_msg: String,
}

impl App {
    pub async fn new(data_dir: PathBuf) -> Self {
        let app_state = AppState::new(data_dir).await.ok();
        let profiles = match &app_state {
            Some(state) => state.get_profiles().await.unwrap_or_default(),
            None => vec![],
        };

        let connections = ConnectionsScreen::new(profiles.clone());

        Self {
            screen: Screen::Connections,
            app_state,
            conn_mgr: ConnectionManager::new(),
            profiles,
            connections,
            workspace: WorkspaceScreen::new(),
            active_connection_id: None,
            active_profile: None,
            status_msg: String::new(),
        }
    }

    pub fn render(&mut self, frame: &mut Frame) {
        match self.screen {
            Screen::Connections => self.connections.render(frame, &self.status_msg),
            Screen::Workspace => self.workspace.render(frame, &self.status_msg),
        }
    }

    /// Returns true if the app should quit.
    pub async fn handle_key(&mut self, key: KeyEvent) -> bool {
        match self.screen {
            Screen::Connections => match self.connections.handle_key(key) {
                ConnectionAction::Quit => return true,
                ConnectionAction::Connect(idx) => self.do_connect(idx).await,
                ConnectionAction::Delete(idx) => self.do_delete(idx).await,
                ConnectionAction::Save(profile, password) => self.do_save(profile, password).await,
                ConnectionAction::None => self.status_msg.clear(),
            },
            Screen::Workspace => {
                self.status_msg.clear();
                match self.workspace.handle_key(key) {
                    WorkspaceAction::SaveQuery(name, query) => self.save_query(name, query).await,
                    WorkspaceAction::EmptyQuery => {
                        self.status_msg = "Enter a query before saving".into()
                    }
                    WorkspaceAction::Execute(query) => self.do_execute(query).await,
                    WorkspaceAction::BackToConnections => self.do_disconnect().await,
                    WorkspaceAction::ExpandNode(name) => self.do_expand_node(name).await,
                    WorkspaceAction::CollapseNode(name) => self.workspace.collapse_node(&name),
                    WorkspaceAction::None => {}
                }
            }
        }
        false
    }

    async fn do_connect(&mut self, idx: usize) {
        let Some(profile) = self.profiles.get(idx).cloned() else {
            return;
        };
        match self.open_profile(&profile, None).await {
            Ok(id) => self.enter_workspace(id, profile).await,
            Err(error) => {
                self.connections
                    .edit_profile(idx, profile.db_type != DatabaseType::Sqlite);
                self.status_msg = format!("Update details and retry. {}", error.message);
            }
        }
    }

    async fn open_profile(
        &self,
        profile: &ConnectionProfile,
        replacement: Option<&str>,
    ) -> Result<Uuid, AppError> {
        let password = match replacement {
            Some(value) => Some(value.to_owned()),
            None if profile.db_type == DatabaseType::Sqlite => None,
            None => keychain::get_password(&profile.id)?,
        };
        let config = querylens_core::db::adapter::ConnectionConfig {
            host: profile.host.clone(),
            port: profile.port,
            username: profile.username.clone(),
            password,
            database: profile.database.clone(),
            use_tls: profile.use_tls,
            read_only: profile.read_only,
            timeout_ms: profile.timeout_ms,
            options: profile.options.clone(),
        };

        self.conn_mgr
            .connect(profile.name.clone(), profile.db_type.clone(), config)
            .await
            .map_err(AppError::from)
    }

    async fn enter_workspace(&mut self, id: Uuid, profile: ConnectionProfile) {
        self.active_connection_id = Some(id);
        self.active_profile = Some(profile.clone());
        self.status_msg.clear();

        // Load structure tree, saved queries, and history
        let structures = self
            .conn_mgr
            .list_structures(&id, None)
            .await
            .unwrap_or_default();
        let saved_queries = match &self.app_state {
            Some(state) => state.get_saved_queries(Some(&id)).await.unwrap_or_default(),
            None => vec![],
        };
        let history = match &self.app_state {
            Some(state) => state.get_history(100).await.unwrap_or_default(),
            None => vec![],
        };
        self.workspace = WorkspaceScreen::new();
        self.workspace.structures = structures;
        self.workspace.saved_queries = saved_queries;
        self.workspace.history = history;
        self.workspace.connection_name = profile.name.clone();
        self.workspace.rebuild_tree();
        self.screen = Screen::Workspace;
    }

    async fn do_disconnect(&mut self) {
        if let Some(id) = self.active_connection_id.take() {
            let _ = self.conn_mgr.disconnect(&id).await;
        }
        self.active_profile = None;
        self.status_msg.clear();
        self.screen = Screen::Connections;
    }

    async fn do_delete(&mut self, idx: usize) {
        if idx >= self.profiles.len() {
            return;
        }
        let profile = &self.profiles[idx];
        let id = profile.id;
        let _ = querylens_core::state::keychain::delete_password(&id);
        if let Some(state) = &self.app_state {
            let _ = state.delete_profile(&id).await;
        }
        self.profiles.remove(idx);
        self.connections = ConnectionsScreen::new(self.profiles.clone());
        self.status_msg = "Connection deleted".to_string();
    }

    async fn do_save(&mut self, profile: ConnectionProfile, password: Option<String>) {
        let Some(state) = &self.app_state else {
            self.status_msg = "Local storage unavailable".into();
            return;
        };
        let editing = self.profiles.iter().any(|p| p.id == profile.id);
        let connection = if editing {
            match self.open_profile(&profile, password.as_deref()).await {
                Ok(id) => Some(id),
                Err(err) => {
                    self.status_msg = format!("Changes not saved. {}", err.message);
                    return;
                }
            }
        } else {
            None
        };
        if let Err(err) = state
            .save_profile_with_password(&profile, password.as_deref())
            .await
        {
            if let Some(id) = connection {
                let _ = self.conn_mgr.disconnect(&id).await;
            }
            self.status_msg = format!("Save failed: {err}");
            return;
        }
        self.profiles.retain(|p| p.id != profile.id);
        self.profiles.push(profile.clone());
        self.profiles.sort_by(|a, b| a.name.cmp(&b.name));
        self.connections = ConnectionsScreen::new(self.profiles.clone());
        if let Some(id) = connection {
            self.enter_workspace(id, profile).await;
        } else {
            self.status_msg = "Connection saved".into();
        }
    }

    async fn do_expand_node(&mut self, name: String) {
        let Some(id) = self.active_connection_id else {
            return;
        };
        match self.conn_mgr.list_structures(&id, Some(&name)).await {
            Ok(children) => {
                self.workspace.insert_children(&name, children);
            }
            Err(e) => {
                self.status_msg = format!("Error: {}", e);
            }
        }
    }

    async fn save_query(&mut self, name: String, query: String) {
        let Some(state) = &self.app_state else {
            self.status_msg = "Cannot save query: local storage unavailable".into();
            return;
        };
        let now = chrono::Utc::now().to_rfc3339();
        let saved = SavedQuery {
            id: Uuid::new_v4(),
            name,
            query,
            connection_id: None,
            created_at: now.clone(),
            updated_at: now,
        };
        match state.save_query(&saved).await {
            Ok(()) => {
                self.status_msg = format!("Saved query: {}", saved.name);
                self.workspace.add_saved(saved);
            }
            Err(err) => self.status_msg = format!("Save failed: {err}"),
        }
    }

    async fn do_execute(&mut self, query: String) {
        let Some(id) = self.active_connection_id else {
            self.status_msg = "Not connected".to_string();
            return;
        };
        self.status_msg.clear();
        let options = querylens_core::db::adapter::QueryOptions::default();
        let result = self.conn_mgr.execute_query(&id, &query, &options).await;
        let entry = QueryHistoryEntry {
            id: Uuid::new_v4(),
            connection_id: id,
            connection_name: self.workspace.connection_name.clone(),
            query,
            execution_time_ms: result.as_ref().map_or(0, |r| r.execution_time_ms),
            row_count: result.as_ref().ok().map(|r| r.row_count),
            error: result.as_ref().err().map(|err| err.to_string()),
            executed_at: chrono::Utc::now().to_rfc3339(),
        };
        if let Some(state) = &self.app_state {
            if let Err(err) = state.add_history(&entry).await {
                self.status_msg = format!("History not persisted: {err}");
            }
        } else {
            self.status_msg = "History not persisted: local storage unavailable".into();
        }
        self.workspace.add_history(entry);
        self.workspace
            .show_result(result.map_err(|err| format!("Query error: {err}")));
    }
}

// Action types returned by each screen's key handler.

pub enum ConnectionAction {
    None,
    Quit,
    Connect(usize),
    Delete(usize),
    Save(ConnectionProfile, Option<String>),
}

pub enum WorkspaceAction {
    None,
    Execute(String),
    SaveQuery(String, String),
    EmptyQuery,
    BackToConnections,
    ExpandNode(String),
    CollapseNode(String),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyModifiers};
    use querylens_core::db::{adapter::ConnectionConfig, types::DatabaseType};

    async fn type_text(app: &mut App, text: &str) {
        for c in text.chars() {
            app.handle_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE))
                .await;
        }
    }

    #[tokio::test]
    async fn failed_saved_connection_can_be_corrected_and_reopened() {
        use crate::screens::connections::Mode;
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::new(dir.path().into()).await;
        let profile = ConnectionProfile {
            id: Uuid::new_v4(),
            name: "local".into(),
            db_type: DatabaseType::Sqlite,
            host: None,
            port: None,
            username: None,
            database: None,
            use_tls: true,
            read_only: true,
            timeout_ms: 4321,
            options: [("setting".into(), "value".into())].into(),
            created_at: "original".into(),
            updated_at: "original".into(),
        };
        app.do_save(profile.clone(), None).await;
        let enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
        app.handle_key(enter).await;
        assert_eq!(app.connections.mode, Mode::EditForm(0));
        type_text(&mut app, " edited").await;
        app.handle_key(enter).await;
        assert_eq!(app.connections.mode, Mode::EditForm(0));
        assert_eq!(
            app.app_state
                .as_ref()
                .unwrap()
                .get_profiles()
                .await
                .unwrap()[0]
                .name,
            "local"
        );
        for _ in 0..5 {
            app.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE))
                .await;
        }
        type_text(&mut app, ":memory:").await;
        app.handle_key(enter).await;
        assert_eq!(app.screen, Screen::Workspace);
        app.do_disconnect().await;
        drop(app);

        let mut app = App::new(dir.path().into()).await;
        assert_eq!(app.profiles.len(), 1);
        let updated = &app.profiles[0];
        assert_eq!(updated.id, profile.id);
        assert_eq!(updated.name, "local edited");
        assert_eq!(updated.created_at, profile.created_at);
        assert!(updated.read_only && updated.use_tls);
        assert_eq!(updated.options, profile.options);
        assert_eq!(updated.timeout_ms, profile.timeout_ms);
        app.handle_key(enter).await;
        assert_eq!(app.screen, Screen::Workspace);
    }

    #[tokio::test]
    async fn saved_queries_and_each_execution_survive_restart() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::new(dir.path().into()).await;
        let config = ConnectionConfig {
            database: Some(":memory:".into()),
            ..Default::default()
        };
        let id = app
            .conn_mgr
            .connect("local".into(), DatabaseType::Sqlite, config)
            .await
            .unwrap();
        app.active_connection_id = Some(id);
        app.workspace.connection_name = "local".into();
        app.screen = Screen::Workspace;
        let ctrl = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
        let enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);

        app.handle_key(ctrl('s')).await;
        assert!(app.status_msg.contains("before saving"));
        type_text(&mut app, "SELECT 1").await;
        app.handle_key(ctrl('s')).await;
        type_text(&mut app, "cancel").await;
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE))
            .await;
        assert!(app.workspace.saved_queries.is_empty());

        app.handle_key(ctrl('r')).await;
        app.handle_key(ctrl('s')).await;
        app.handle_key(enter).await;
        type_text(&mut app, " First ").await;
        app.handle_key(enter).await;
        assert_eq!(app.workspace.saved_queries[0].name, "First");
        assert_eq!(app.workspace.history.len(), 1);
        app.handle_key(ctrl('r')).await;
        app.handle_key(ctrl('t')).await;
        type_text(&mut app, "SELECT FROM").await;
        app.handle_key(ctrl('r')).await;
        assert_eq!(app.workspace.history.len(), 3);
        assert!(app.workspace.history[0].error.is_some());
        drop(app);

        let state = AppState::new(dir.path().into()).await.unwrap();
        let saved = state
            .get_saved_queries(Some(&Uuid::new_v4()))
            .await
            .unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].query, "SELECT 1");
        let history = state.get_history(100).await.unwrap();
        assert_eq!(history.len(), 3);
        assert_eq!(history[0].query, "SELECT FROM");
        assert!(history[0].error.is_some());
        assert_eq!(history[1].row_count, Some(1));
        assert_eq!(history[2].connection_name, "local");
    }
}
