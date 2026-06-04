use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, BorderType, Borders, Padding};

pub(super) fn accent_color() -> Color {
    Color::Rgb(255, 145, 0)
}

fn accent_soft() -> Color {
    Color::Rgb(120, 78, 20)
}

pub(super) fn primary_style() -> Style {
    Style::default().fg(Color::Rgb(232, 232, 232))
}

pub(super) fn surface_style() -> Style {
    Style::default().fg(Color::Gray)
}

pub(super) fn muted_style() -> Style {
    Style::default().fg(Color::DarkGray)
}

pub(super) fn title_style() -> Style {
    Style::default()
        .fg(accent_color())
        .add_modifier(Modifier::BOLD)
}

pub(super) fn selected_style() -> Style {
    Style::default()
        .fg(accent_color())
        .add_modifier(Modifier::BOLD)
}

pub(super) fn selected_row_style() -> Style {
    Style::default()
        .fg(accent_color())
        .bg(Color::Rgb(38, 28, 12))
        .add_modifier(Modifier::BOLD)
}

pub(super) fn success_style() -> Style {
    Style::default()
        .fg(Color::Rgb(120, 200, 120))
        .add_modifier(Modifier::BOLD)
}

pub(super) fn error_style() -> Style {
    Style::default().fg(Color::Red).add_modifier(Modifier::BOLD)
}

pub(super) fn key_style() -> Style {
    Style::default()
        .fg(Color::Black)
        .bg(accent_color())
        .add_modifier(Modifier::BOLD)
}

/// A rounded, accent-bordered panel with an optional title.
pub(super) fn panel(title: &str) -> Block<'_> {
    let mut block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(accent_soft()))
        .padding(Padding::horizontal(1));
    if !title.is_empty() {
        block = block.title(Line::from(format!(" {title} ")).style(title_style()));
    }
    block
}
