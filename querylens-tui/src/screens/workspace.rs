// Workspace screen — split view with tabbed left panel (Structure/Saved/History) and query editor (right).

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};
use std::collections::{HashMap, HashSet};

use querylens_core::db::types::StructureNode;
use querylens_core::state::models::{QueryHistoryEntry, SavedQuery};

use super::results::ResultsScreen;
use crate::app::WorkspaceAction;
use crate::widgets::shortcuts::render_shortcuts;
use querylens_core::db::types::QueryResult;

#[derive(Debug, Clone, PartialEq)]
enum Panel {
    Left,
    Query,
    Results,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LeftTab {
    Structure,
    Saved,
    History,
}

/// A flattened tree entry for display.
#[derive(Clone)]
struct TreeEntry {
    node: StructureNode,
    depth: usize,
    expandable: bool,
}

/// Single query tab with its own editor state.
struct QueryTab {
    name: String,
    lines: Vec<String>,
    cursor_row: usize,
    cursor_col: usize,
    result: Option<Result<ResultsScreen, String>>,
}

impl QueryTab {
    fn new(name: String) -> Self {
        Self {
            name,
            lines: vec![String::new()],
            cursor_row: 0,
            cursor_col: 0,
            result: None,
        }
    }
}

pub struct WorkspaceScreen {
    pub structures: Vec<StructureNode>,
    pub saved_queries: Vec<SavedQuery>,
    pub history: Vec<QueryHistoryEntry>,
    pub connection_name: String,
    panel: Panel,
    pub left_tab: LeftTab,
    // Structure tree state
    tree: Vec<TreeEntry>,
    expanded: HashSet<String>,
    children_cache: HashMap<String, Vec<StructureNode>>,
    struct_selected: usize,
    // Saved queries panel state
    saved_selected: usize,
    // History panel state
    history_selected: usize,
    // Query tabs
    tabs: Vec<QueryTab>,
    active_tab: usize,
    next_tab_num: usize,
    picking_tab: bool,
    save_name: Option<String>,
}

impl WorkspaceScreen {
    pub fn new() -> Self {
        Self {
            structures: vec![],
            saved_queries: vec![],
            history: vec![],
            connection_name: String::new(),
            panel: Panel::Query,
            left_tab: LeftTab::Structure,
            tree: vec![],
            expanded: HashSet::new(),
            children_cache: HashMap::new(),
            struct_selected: 0,
            saved_selected: 0,
            history_selected: 0,
            tabs: vec![QueryTab::new("Query 1".into())],
            active_tab: 0,
            next_tab_num: 2,
            picking_tab: false,
            save_name: None,
        }
    }

    /// Rebuild the flat tree from top-level structures + expanded children.
    pub fn rebuild_tree(&mut self) {
        self.tree.clear();
        for node in &self.structures {
            let name = node_name(node);
            let expandable = is_expandable(node);
            self.tree.push(TreeEntry {
                node: node.clone(),
                depth: 0,
                expandable,
            });
            if self.expanded.contains(&name) {
                if let Some(children) = self.children_cache.get(&name) {
                    for child in children {
                        let child_expandable = is_expandable(child);
                        self.tree.push(TreeEntry {
                            node: child.clone(),
                            depth: 1,
                            expandable: child_expandable,
                        });
                    }
                }
            }
        }
        // Clamp selection
        if !self.tree.is_empty() && self.struct_selected >= self.tree.len() {
            self.struct_selected = self.tree.len() - 1;
        }
    }

    /// Insert children after expanding a node.
    pub fn insert_children(&mut self, parent_name: &str, children: Vec<StructureNode>) {
        self.expanded.insert(parent_name.to_string());
        self.children_cache
            .insert(parent_name.to_string(), children);
        self.rebuild_tree();
    }

    /// Collapse a node and remove its children from view.
    pub fn collapse_node(&mut self, name: &str) {
        self.expanded.remove(name);
        self.rebuild_tree();
    }

    pub fn render(&self, frame: &mut Frame, status: &str) {
        let size = frame.area();

        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(1), Constraint::Length(3)])
            .split(size);

        let main = chunks[0];
        let bar = chunks[1];

        // Split main into left panel and query editor
        let panels = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(35), Constraint::Percentage(65)])
            .split(main);

        self.render_left_panel(frame, panels[0]);
        let result = self.tabs[self.active_tab].result.as_ref();
        if let Some(Ok(table)) = result {
            let areas = Layout::vertical([Constraint::Ratio(2, 5), Constraint::Ratio(3, 5)])
                .split(panels[1]);
            self.render_query(frame, areas[0]);
            table.render(frame, areas[1], self.panel == Panel::Results);
        } else {
            self.render_query(frame, panels[1]);
        }

        if let Some(name) = &self.save_name {
            let prompt = format!("Save as: {name}▏");
            render_shortcuts(frame, bar, &[("Enter", "Save"), ("Esc", "Cancel")], &prompt);
            return;
        }
        let mut bindings = vec![
            ("Ctrl+R", "Run"),
            ("Ctrl+S", "Save"),
            ("Ctrl+P/N", "Prev/Next"),
            ("Ctrl+G", "1-9"),
            ("Tab", "Panel"),
            ("Ctrl+E", "Disconnect"),
        ];
        match self.panel {
            Panel::Left => bindings.extend([("←→", "Tabs"), ("Enter", "Open")]),
            Panel::Query => bindings.extend([("Ctrl+T", "New"), ("Ctrl+W", "Close")]),
            Panel::Results => bindings.extend([("Arrows", "Scroll"), ("Esc", "Edit")]),
        }
        let message = if self.picking_tab {
            "Go to query tab (1-9)  Esc Cancel"
        } else if !status.is_empty() {
            status
        } else if let Some(Err(error)) = result {
            error
        } else {
            ""
        };
        render_shortcuts(frame, bar, &bindings, message);
    }

    pub fn add_saved(&mut self, saved: SavedQuery) {
        self.saved_selected = self
            .saved_queries
            .partition_point(|item| item.name < saved.name);
        self.saved_queries.insert(self.saved_selected, saved);
        self.left_tab = LeftTab::Saved;
    }

    pub fn add_history(&mut self, entry: QueryHistoryEntry) {
        self.history.insert(0, entry);
        self.history.truncate(100);
        self.history_selected = 0;
    }

    pub fn show_result(&mut self, result: Result<QueryResult, String>) {
        self.panel = if result.is_ok() {
            Panel::Results
        } else {
            Panel::Query
        };
        self.tabs[self.active_tab].result = Some(result.map(ResultsScreen::from_result));
    }

    fn render_left_panel(&self, frame: &mut Frame, area: Rect) {
        let border_style = if self.panel == Panel::Left {
            Style::default().fg(Color::Blue)
        } else {
            Style::default().fg(Color::DarkGray)
        };

        // Build tab header: ◀ Structure | Saved | History ▶
        let tabs = [
            ("Structure", LeftTab::Structure),
            ("Saved", LeftTab::Saved),
            ("History", LeftTab::History),
        ];
        let tab_spans: Vec<Span> = tabs
            .iter()
            .enumerate()
            .map(|(i, (label, tab))| {
                let sep = if i > 0 { " │ " } else { "" };
                let style = if *tab == self.left_tab {
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(Color::DarkGray)
                };
                Span::styled(format!("{}{}", sep, label), style)
            })
            .collect();

        let title_line = Line::from(
            vec![Span::styled("◀ ", Style::default().fg(Color::DarkGray))]
                .into_iter()
                .chain(tab_spans.into_iter())
                .chain(std::iter::once(Span::styled(
                    " ▶",
                    Style::default().fg(Color::DarkGray),
                )))
                .collect::<Vec<_>>(),
        );

        let conn_status = if self.connection_name.is_empty() {
            Line::from(Span::styled(
                " Not Connected ",
                Style::default().fg(Color::Red),
            ))
        } else {
            Line::from(Span::styled(
                format!(" {} ", self.connection_name),
                Style::default().fg(Color::Green),
            ))
        };

        let block = Block::default()
            .title(title_line)
            .title_bottom(conn_status)
            .borders(Borders::ALL)
            .border_style(border_style);
        let inner = block.inner(area);
        frame.render_widget(block, area);

        match self.left_tab {
            LeftTab::Structure => self.render_structure_content(frame, inner),
            LeftTab::Saved => self.render_saved_content(frame, inner),
            LeftTab::History => self.render_history_content(frame, inner),
        }
    }

    fn render_structure_content(&self, frame: &mut Frame, area: Rect) {
        if self.tree.is_empty() {
            let msg = Paragraph::new("  (empty)").style(Style::default().fg(Color::DarkGray));
            frame.render_widget(msg, area);
            return;
        }

        let visible_count = area.height as usize;
        let scroll_offset = if self.struct_selected >= visible_count {
            self.struct_selected - visible_count + 1
        } else {
            0
        };

        let mut lines = Vec::new();
        for (i, entry) in self
            .tree
            .iter()
            .enumerate()
            .skip(scroll_offset)
            .take(visible_count)
        {
            let is_selected = i == self.struct_selected && self.panel == Panel::Left;
            let (icon, name, detail) = structure_display(&entry.node);
            let indent = "  ".repeat(entry.depth);

            // Expand/collapse indicator for expandable nodes
            let toggle = if entry.expandable {
                let node_name = node_name(&entry.node);
                if self.expanded.contains(&node_name) {
                    "▾ "
                } else {
                    "▸ "
                }
            } else {
                "  "
            };

            let marker = if is_selected && entry.depth == 0 {
                "▸"
            } else if is_selected {
                "›"
            } else {
                " "
            };

            let mut spans = vec![
                Span::styled(
                    format!("{}{}", marker, indent),
                    Style::default().fg(Color::Yellow),
                ),
                Span::styled(toggle, Style::default().fg(Color::DarkGray)),
                Span::styled(icon, Style::default().fg(Color::Blue)),
                Span::raw(" "),
            ];

            let name_style = if is_selected {
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD)
            } else if entry.depth == 0 {
                Style::default().fg(Color::Green)
            } else {
                Style::default().fg(Color::Cyan)
            };
            spans.push(Span::styled(name, name_style));

            if !detail.is_empty() {
                spans.push(Span::styled(
                    format!(" ({})", detail),
                    Style::default().fg(Color::DarkGray),
                ));
            }

            lines.push(Line::from(spans));
        }

        frame.render_widget(Paragraph::new(lines), area);
    }

    fn render_saved_content(&self, frame: &mut Frame, area: Rect) {
        if self.saved_queries.is_empty() {
            let msg =
                Paragraph::new("  No saved queries").style(Style::default().fg(Color::DarkGray));
            frame.render_widget(msg, area);
            return;
        }

        let visible_count = area.height as usize;
        let scroll_offset = if self.saved_selected >= visible_count {
            self.saved_selected - visible_count + 1
        } else {
            0
        };

        let mut lines = Vec::new();
        for (i, sq) in self
            .saved_queries
            .iter()
            .enumerate()
            .skip(scroll_offset)
            .take(visible_count)
        {
            let is_selected = i == self.saved_selected && self.panel == Panel::Left;
            let prefix = if is_selected { "▸ " } else { "  " };

            let name_style = if is_selected {
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::Cyan)
            };

            // Show name and first line of query as preview
            let preview: String = sq
                .query
                .lines()
                .next()
                .unwrap_or("")
                .chars()
                .take(30)
                .collect();
            let spans = vec![
                Span::styled(prefix, Style::default().fg(Color::Yellow)),
                Span::styled(&sq.name, name_style),
                Span::styled(
                    format!("  {}", preview),
                    Style::default().fg(Color::DarkGray),
                ),
            ];
            lines.push(Line::from(spans));
        }

        frame.render_widget(Paragraph::new(lines), area);
    }

    fn render_history_content(&self, frame: &mut Frame, area: Rect) {
        if self.history.is_empty() {
            let msg =
                Paragraph::new("  No query history").style(Style::default().fg(Color::DarkGray));
            frame.render_widget(msg, area);
            return;
        }

        let visible_count = area.height as usize;
        let scroll_offset = if self.history_selected >= visible_count {
            self.history_selected - visible_count + 1
        } else {
            0
        };

        let mut lines = Vec::new();
        for (i, entry) in self
            .history
            .iter()
            .enumerate()
            .skip(scroll_offset)
            .take(visible_count)
        {
            let is_selected = i == self.history_selected && self.panel == Panel::Left;
            let prefix = if is_selected { "▸ " } else { "  " };

            let name_style = if is_selected {
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::Yellow)
            };

            // Show first line of query + execution time
            let preview: String = entry
                .query
                .lines()
                .next()
                .unwrap_or("")
                .chars()
                .take(25)
                .collect();
            let time_info = if entry.error.is_some() {
                "✗".to_string()
            } else {
                format!("{}ms", entry.execution_time_ms)
            };

            let spans = vec![
                Span::styled(prefix, Style::default().fg(Color::Yellow)),
                Span::styled(preview, name_style),
                Span::styled(
                    format!("  {}", time_info),
                    Style::default().fg(Color::DarkGray),
                ),
            ];
            lines.push(Line::from(spans));
        }

        frame.render_widget(Paragraph::new(lines), area);
    }

    fn render_query(&self, frame: &mut Frame, area: Rect) {
        let border_style = if self.panel == Panel::Query {
            Style::default().fg(Color::Blue)
        } else {
            Style::default().fg(Color::DarkGray)
        };
        let title = Line::from(vec![
            Span::styled(" Query ", Style::default().fg(Color::White).add_modifier(Modifier::BOLD)),
            Span::styled(
                format!("{}/{} ", self.active_tab + 1, self.tabs.len()),
                Style::default().fg(Color::Yellow),
            ),
        ]);
        let block = Block::default()
            .title(title)
            .borders(Borders::ALL)
            .border_style(border_style);
        let inner = block.inner(area);
        frame.render_widget(block, area);

        // Tab bar (1 line) + editor below
        let tab_bar_height = 1u16;
        let tab_area = Rect {
            height: tab_bar_height,
            ..inner
        };
        let editor_area = Rect {
            y: inner.y + tab_bar_height,
            height: inner.height.saturating_sub(tab_bar_height),
            ..inner
        };

        // Render tab bar
        let mut tab_spans: Vec<Span> = Vec::new();
        let mut first = self.active_tab;
        let mut width = self.tabs[first].name.len();
        while first > 0 {
            width += 3 + self.tabs[first - 1].name.len();
            if width > inner.width as usize {
                break;
            }
            first -= 1;
        }
        for (i, tab) in self.tabs.iter().enumerate().skip(first) {
            if i > first {
                tab_spans.push(Span::styled(" │ ", Style::default().fg(Color::DarkGray)));
            }
            let style = if i == self.active_tab {
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::DarkGray)
            };
            tab_spans.push(Span::styled(&tab.name, style));
        }
        tab_spans.push(Span::styled("  +", Style::default().fg(Color::DarkGray)));
        frame.render_widget(Paragraph::new(Line::from(tab_spans)), tab_area);

        // Render active tab's editor
        let tab = &self.tabs[self.active_tab];
        let text: String = tab.lines.join("\n");
        let p = Paragraph::new(text)
            .style(Style::default().fg(Color::White))
            .wrap(Wrap { trim: false });
        frame.render_widget(p, editor_area);

        if self.panel == Panel::Query && self.save_name.is_none() {
            let cx = editor_area.x + tab.cursor_col as u16;
            let cy = editor_area.y + tab.cursor_row as u16;
            if cx < editor_area.x + editor_area.width && cy < editor_area.y + editor_area.height {
                frame.set_cursor_position(Position::new(cx, cy));
            }
        }
    }

    fn active_query_text(&self) -> String {
        self.tabs[self.active_tab]
            .lines
            .join("\n")
            .trim()
            .to_string()
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> WorkspaceAction {
        if let Some(name) = &mut self.save_name {
            match key.code {
                KeyCode::Esc => self.save_name = None,
                KeyCode::Enter if !name.trim().is_empty() => {
                    let name = name.trim().to_owned();
                    self.save_name = None;
                    return WorkspaceAction::SaveQuery(name, self.active_query_text());
                }
                KeyCode::Backspace => {
                    name.pop();
                }
                KeyCode::Char(c)
                    if !key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                {
                    name.push(c)
                }
                _ => {}
            }
            return WorkspaceAction::None;
        }

        // Some terminals reserve Ctrl+digits or send plain Enter for Ctrl+Enter.
        if self.picking_tab {
            self.picking_tab = false;
            if let KeyCode::Char(digit @ '1'..='9') = key.code {
                self.select_tab(digit as usize - '1' as usize);
            }
            return WorkspaceAction::None;
        }

        if key.modifiers.contains(KeyModifiers::CONTROL) {
            match key.code {
                KeyCode::Char('s') => {
                    if self.active_query_text().is_empty() {
                        return WorkspaceAction::EmptyQuery;
                    }
                    self.save_name = Some(String::new());
                }
                KeyCode::Char('r') | KeyCode::Enter => {
                    let query = self.active_query_text();
                    if !query.is_empty() {
                        return WorkspaceAction::Execute(query);
                    }
                }
                KeyCode::Char('p') => {
                    self.select_tab((self.active_tab + self.tabs.len() - 1) % self.tabs.len())
                }
                KeyCode::Char('n') => self.select_tab((self.active_tab + 1) % self.tabs.len()),
                KeyCode::Char('g') => self.picking_tab = true,
                KeyCode::Char(digit @ '1'..='9') => self.select_tab(digit as usize - '1' as usize),
                KeyCode::Char('e') => return WorkspaceAction::BackToConnections,
                // Ctrl+T: new query tab
                KeyCode::Char('t') => {
                    let name = format!("Query {}", self.next_tab_num);
                    self.next_tab_num += 1;
                    self.tabs.push(QueryTab::new(name));
                    self.active_tab = self.tabs.len() - 1;
                    self.panel = Panel::Query;
                    return WorkspaceAction::None;
                }
                // Ctrl+W: close current tab (keep at least one)
                KeyCode::Char('w') => {
                    if self.tabs.len() > 1 {
                        self.tabs.remove(self.active_tab);
                        self.panel = Panel::Query;
                        if self.active_tab >= self.tabs.len() {
                            self.active_tab = self.tabs.len() - 1;
                        }
                    }
                    return WorkspaceAction::None;
                }
                _ => {}
            }
            return WorkspaceAction::None;
        }

        // Tab switching between panels
        if key.code == KeyCode::Tab && !key.modifiers.contains(KeyModifiers::SHIFT) {
            self.panel = match self.panel {
                Panel::Query => Panel::Left,
                Panel::Left if matches!(self.tabs[self.active_tab].result, Some(Ok(_))) => {
                    Panel::Results
                }
                Panel::Left | Panel::Results => Panel::Query,
            };
            return WorkspaceAction::None;
        }

        // < and > to switch left panel tabs (when left panel is focused)
        if self.panel == Panel::Left {
            match key.code {
                KeyCode::Left => {
                    self.left_tab = match self.left_tab {
                        LeftTab::Structure => LeftTab::History,
                        LeftTab::Saved => LeftTab::Structure,
                        LeftTab::History => LeftTab::Saved,
                    };
                    return WorkspaceAction::None;
                }
                KeyCode::Right => {
                    self.left_tab = match self.left_tab {
                        LeftTab::Structure => LeftTab::Saved,
                        LeftTab::Saved => LeftTab::History,
                        LeftTab::History => LeftTab::Structure,
                    };
                    return WorkspaceAction::None;
                }
                _ => {}
            }
        }

        match self.panel {
            Panel::Left => self.handle_left_key(key),
            Panel::Query => self.handle_query_key(key),
            Panel::Results => {
                if key.code == KeyCode::Esc {
                    self.panel = Panel::Query;
                } else if let Some(Ok(table)) = &mut self.tabs[self.active_tab].result {
                    table.handle_key(key.code);
                }
                WorkspaceAction::None
            }
        }
    }

    fn select_tab(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.active_tab = index;
            self.panel = Panel::Query;
        }
    }

    fn handle_left_key(&mut self, key: KeyEvent) -> WorkspaceAction {
        match self.left_tab {
            LeftTab::Structure => self.handle_structure_key(key),
            LeftTab::Saved => self.handle_saved_key(key),
            LeftTab::History => self.handle_history_key(key),
        }
    }

    fn handle_structure_key(&mut self, key: KeyEvent) -> WorkspaceAction {
        match key.code {
            KeyCode::Up => {
                if self.struct_selected > 0 {
                    self.struct_selected -= 1;
                }
            }
            KeyCode::Down => {
                if self.struct_selected + 1 < self.tree.len() {
                    self.struct_selected += 1;
                }
            }
            KeyCode::Enter => {
                if let Some(entry) = self.tree.get(self.struct_selected) {
                    let name = node_name(&entry.node);
                    if entry.expandable {
                        // Toggle expand/collapse
                        if self.expanded.contains(&name) {
                            return WorkspaceAction::CollapseNode(name);
                        } else {
                            return WorkspaceAction::ExpandNode(name);
                        }
                    } else if let Some(query) = generate_select(&entry.node) {
                        // Load SELECT into active tab editor
                        let tab = &mut self.tabs[self.active_tab];
                        tab.result = None;
                        tab.lines = query.lines().map(|l| l.to_string()).collect();
                        tab.cursor_row = 0;
                        tab.cursor_col = 0;
                        self.panel = Panel::Query;
                    }
                }
            }
            _ => {}
        }
        WorkspaceAction::None
    }

    fn handle_saved_key(&mut self, key: KeyEvent) -> WorkspaceAction {
        match key.code {
            KeyCode::Up => {
                if self.saved_selected > 0 {
                    self.saved_selected -= 1;
                }
            }
            KeyCode::Down => {
                if self.saved_selected + 1 < self.saved_queries.len() {
                    self.saved_selected += 1;
                }
            }
            KeyCode::Enter => {
                // Load saved query into active tab editor
                if let Some(sq) = self.saved_queries.get(self.saved_selected) {
                    let tab = &mut self.tabs[self.active_tab];
                    tab.result = None;
                    tab.lines = sq.query.lines().map(|l| l.to_string()).collect();
                    if tab.lines.is_empty() {
                        tab.lines.push(String::new());
                    }
                    tab.cursor_row = 0;
                    tab.cursor_col = 0;
                    self.panel = Panel::Query;
                }
            }
            _ => {}
        }
        WorkspaceAction::None
    }

    fn handle_history_key(&mut self, key: KeyEvent) -> WorkspaceAction {
        match key.code {
            KeyCode::Up => {
                if self.history_selected > 0 {
                    self.history_selected -= 1;
                }
            }
            KeyCode::Down => {
                if self.history_selected + 1 < self.history.len() {
                    self.history_selected += 1;
                }
            }
            KeyCode::Enter => {
                // Load history query into active tab editor
                if let Some(entry) = self.history.get(self.history_selected) {
                    let tab = &mut self.tabs[self.active_tab];
                    tab.result = None;
                    tab.lines = entry.query.lines().map(|l| l.to_string()).collect();
                    if tab.lines.is_empty() {
                        tab.lines.push(String::new());
                    }
                    tab.cursor_row = 0;
                    tab.cursor_col = 0;
                    self.panel = Panel::Query;
                }
            }
            _ => {}
        }
        WorkspaceAction::None
    }

    fn handle_query_key(&mut self, key: KeyEvent) -> WorkspaceAction {
        let tab = &mut self.tabs[self.active_tab];
        match key.code {
            KeyCode::Char(c) => {
                if tab.cursor_row < tab.lines.len() {
                    tab.lines[tab.cursor_row].insert(tab.cursor_col, c);
                    tab.cursor_col += 1;
                }
            }
            KeyCode::Backspace => {
                if tab.cursor_col > 0 {
                    tab.cursor_col -= 1;
                    tab.lines[tab.cursor_row].remove(tab.cursor_col);
                } else if tab.cursor_row > 0 {
                    let current_line = tab.lines.remove(tab.cursor_row);
                    tab.cursor_row -= 1;
                    tab.cursor_col = tab.lines[tab.cursor_row].len();
                    tab.lines[tab.cursor_row].push_str(&current_line);
                }
            }
            KeyCode::Enter => {
                let rest = tab.lines[tab.cursor_row].split_off(tab.cursor_col);
                tab.cursor_row += 1;
                tab.cursor_col = 0;
                tab.lines.insert(tab.cursor_row, rest);
            }
            KeyCode::Left => {
                if tab.cursor_col > 0 {
                    tab.cursor_col -= 1;
                } else if tab.cursor_row > 0 {
                    tab.cursor_row -= 1;
                    tab.cursor_col = tab.lines[tab.cursor_row].len();
                }
            }
            KeyCode::Right => {
                if tab.cursor_col < tab.lines[tab.cursor_row].len() {
                    tab.cursor_col += 1;
                } else if tab.cursor_row + 1 < tab.lines.len() {
                    tab.cursor_row += 1;
                    tab.cursor_col = 0;
                }
            }
            KeyCode::Up => {
                if tab.cursor_row > 0 {
                    tab.cursor_row -= 1;
                    tab.cursor_col = tab.cursor_col.min(tab.lines[tab.cursor_row].len());
                }
            }
            KeyCode::Down => {
                if tab.cursor_row + 1 < tab.lines.len() {
                    tab.cursor_row += 1;
                    tab.cursor_col = tab.cursor_col.min(tab.lines[tab.cursor_row].len());
                }
            }
            KeyCode::Home => tab.cursor_col = 0,
            KeyCode::End => tab.cursor_col = tab.lines[tab.cursor_row].len(),
            _ => {}
        }
        WorkspaceAction::None
    }
}

/// Extract display info from a structure node: (icon, name, detail).
fn structure_display(node: &StructureNode) -> (&'static str, String, String) {
    match node {
        StructureNode::Database { name } => ("\u{1f4c1}", name.clone(), String::new()),
        StructureNode::Schema { name } => ("\u{1f4c2}", name.clone(), String::new()),
        StructureNode::Table {
            name,
            row_count_estimate,
        } => {
            let detail = row_count_estimate
                .map(|c| format!("~{} rows", c))
                .unwrap_or_default();
            ("\u{1f4cb}", name.clone(), detail)
        }
        StructureNode::View { name } => ("\u{1f441}", name.clone(), "view".into()),
        StructureNode::Column {
            name, data_type, ..
        } => ("  ", name.clone(), data_type.clone()),
        StructureNode::Index { name, unique, .. } => {
            let detail = if *unique { "unique" } else { "" };
            ("\u{1f511}", name.clone(), detail.into())
        }
        StructureNode::Collection {
            name,
            document_count,
        } => {
            let detail = document_count
                .map(|c| format!("{} docs", c))
                .unwrap_or_default();
            ("\u{1f4e6}", name.clone(), detail)
        }
        StructureNode::KeySpace { name } => ("\u{1f512}", name.clone(), String::new()),
        StructureNode::Bucket { name } => ("\u{1faa3}", name.clone(), String::new()),
        StructureNode::Queue { name, .. } => ("\u{1f4e8}", name.clone(), String::new()),
        StructureNode::Topic {
            name,
            partition_count,
        } => {
            let detail = partition_count
                .map(|c| format!("{} partitions", c))
                .unwrap_or_default();
            ("\u{1f4e2}", name.clone(), detail)
        }
        StructureNode::Graph { name } => ("\u{1f578}", name.clone(), String::new()),
        StructureNode::VectorCollection {
            name,
            vector_count,
            dimension,
        } => {
            let mut parts = vec![];
            if let Some(d) = dimension {
                parts.push(format!("{}d", d));
            }
            if let Some(c) = vector_count {
                parts.push(format!("{} vecs", c));
            }
            ("\u{1f9ed}", name.clone(), parts.join(", "))
        }
    }
}

/// Get the name of a structure node.
fn node_name(node: &StructureNode) -> String {
    match node {
        StructureNode::Database { name }
        | StructureNode::Schema { name }
        | StructureNode::Table { name, .. }
        | StructureNode::View { name }
        | StructureNode::Column { name, .. }
        | StructureNode::Index { name, .. }
        | StructureNode::Collection { name, .. }
        | StructureNode::KeySpace { name }
        | StructureNode::Bucket { name }
        | StructureNode::Queue { name, .. }
        | StructureNode::Topic { name, .. }
        | StructureNode::Graph { name }
        | StructureNode::VectorCollection { name, .. } => name.clone(),
    }
}

/// Whether a node can have children (expandable in tree).
fn is_expandable(node: &StructureNode) -> bool {
    matches!(
        node,
        StructureNode::Database { .. }
            | StructureNode::Schema { .. }
            | StructureNode::KeySpace { .. }
    )
}

/// Generate a SELECT query for table-like nodes.
fn generate_select(node: &StructureNode) -> Option<String> {
    match node {
        StructureNode::Table { name, .. } | StructureNode::View { name } => {
            Some(format!("SELECT *\nFROM {}\nLIMIT 50;", name))
        }
        StructureNode::Collection { name, .. } => Some(format!("db.{}.find({{}}).limit(50)", name)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use querylens_core::db::{
        adapter::{ConnectionConfig, QueryOptions},
        connection::ConnectionManager,
        types::DatabaseType,
    };

    fn ctrl(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::CONTROL)
    }

    fn plain(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn screen(workspace: &WorkspaceScreen) -> String {
        let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| workspace.render(frame, "")).unwrap();
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect()
    }

    #[tokio::test]
    async fn run_from_structure_and_preserve_results_across_tabs() {
        let manager = ConnectionManager::new();
        let config = ConnectionConfig {
            database: Some(":memory:".into()),
            ..Default::default()
        };
        let id = manager
            .connect("test".into(), DatabaseType::Sqlite, config)
            .await
            .unwrap();
        let mut workspace = WorkspaceScreen::new();
        for c in "SELECT 'returned' AS value".chars() {
            workspace.handle_key(plain(KeyCode::Char(c)));
        }
        workspace.handle_key(plain(KeyCode::Tab));
        let WorkspaceAction::Execute(query) = workspace.handle_key(ctrl(KeyCode::Char('r'))) else {
            panic!("Ctrl+R should run the active editor");
        };
        let result = manager
            .execute_query(&id, &query, &QueryOptions::default())
            .await
            .unwrap();
        workspace.show_result(Ok(result));
        let output = screen(&workspace);
        assert!(output.contains("SELECT"));
        assert_eq!(output.matches("returned").count(), 2);
        assert_eq!(workspace.panel, Panel::Results);
        workspace.handle_key(ctrl(KeyCode::Char('t')));
        assert!(!screen(&workspace).contains("returned"));
        workspace.handle_key(ctrl(KeyCode::Char('p')));
        assert_eq!(screen(&workspace).matches("returned").count(), 2);
        assert!(
            matches!(workspace.handle_key(ctrl(KeyCode::Enter)), WorkspaceAction::Execute(q) if q == query)
        );
        workspace.show_result(Err("Query error: invalid SQL".into()));
        let output = screen(&workspace);
        assert!(output.contains("invalid SQL"));
        assert_eq!(output.matches("returned").count(), 1);
    }

    #[test]
    fn switch_by_position_without_inserting_shortcut_characters() {
        let mut workspace = WorkspaceScreen::new();
        for _ in 1..9 {
            workspace.handle_key(ctrl(KeyCode::Char('t')));
        }
        assert!(screen(&workspace).contains("Query 9"));
        workspace.handle_key(ctrl(KeyCode::Char('n')));
        assert_eq!(workspace.active_tab, 0);
        workspace.handle_key(ctrl(KeyCode::Char('9')));
        assert_eq!(workspace.active_tab, 8);
        workspace.handle_key(ctrl(KeyCode::Char('g')));
        workspace.handle_key(plain(KeyCode::Char('3')));
        assert_eq!(workspace.active_tab, 2);
        workspace.handle_key(plain(KeyCode::Enter));
        assert_eq!(workspace.tabs[2].lines, ["", ""]);
        assert!(matches!(
            workspace.handle_key(ctrl(KeyCode::Char('r'))),
            WorkspaceAction::None
        ));
    }
}
