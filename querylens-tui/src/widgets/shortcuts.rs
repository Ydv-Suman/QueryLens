// Shortcuts bar — renders keybinding hints at the bottom of every screen.

use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, Paragraph};

/// Render a shortcuts bar into the given area from (key, description) pairs.
pub fn render_shortcuts(frame: &mut Frame, area: Rect, bindings: &[(&str, &str)], status: &str) {
    let block = Block::default().borders(Borders::TOP);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    // Build the shortcuts line: "key Desc  key Desc  ..."
    let mut spans = Vec::new();
    for (i, (key, desc)) in bindings.iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw("  "));
        }
        spans.push(Span::styled(*key, Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)));
        spans.push(Span::raw(format!(" {}", desc)));
    }

    let shortcuts_line = Line::from(spans);

    // Status message on the second line if present
    if status.is_empty() {
        let p = Paragraph::new(shortcuts_line);
        frame.render_widget(p, inner);
    } else {
        let status_line = Line::from(Span::styled(status, Style::default().fg(Color::Cyan)));
        let text = Text::from(vec![shortcuts_line, status_line]);
        let p = Paragraph::new(text);
        frame.render_widget(p, inner);
    }
}
