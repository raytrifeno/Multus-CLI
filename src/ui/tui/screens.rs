use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, List, ListItem, Paragraph, Wrap};

use crate::cli::MenuItem;
use crate::ui::banner::{brand_name, brand_tagline};
use crate::ui::tui::app::TuiApp;
use crate::ui::tui::config::TuiConfig;
use crate::ui::tui::file_queue::{FileQueue, QueueItemValidation};
use crate::ui::tui::forms::CommandForm;
use crate::ui::tui::icons::{IconSet, command_glyph};
use crate::ui::tui::widgets::{
    accent_color, error_style, key_style, muted_style, panel, primary_style, selected_row_style,
    selected_style, success_style, surface_style, title_style,
};

const COMPACT_WIDTH: u16 = 96;

pub(super) fn render(frame: &mut Frame<'_>, app: &TuiApp) {
    let area = frame.area();
    frame.render_widget(Clear, area);

    let root = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(8),
            Constraint::Length(2),
        ])
        .split(area);

    render_header(frame, root[0], app);
    if let Some(form) = app.active_form() {
        render_form(frame, root[1], form);
    } else if let Some(queue) = app.active_queue() {
        render_queue(frame, root[1], queue, app.config());
    } else {
        render_menu(frame, root[1], app);
    }
    render_footer(
        frame,
        root[2],
        app.active_queue().is_some(),
        app.active_form().is_some(),
    );
}

fn render_header(frame: &mut Frame<'_>, area: Rect, app: &TuiApp) {
    let sep = Span::styled(" | ", muted_style());
    let line = Line::from(vec![
        Span::styled(format!(" {} ", brand_name()), key_style()),
        Span::raw(" "),
        Span::styled(brand_tagline(), surface_style()),
        sep.clone(),
        Span::styled(app.version_line(), muted_style()),
        sep,
        Span::styled(
            format!("{:02}/{:02}", app.selected_index() + 1, app.command_count()),
            selected_style(),
        ),
    ]);
    let header = Paragraph::new(line).block(
        ratatui::widgets::Block::default()
            .borders(ratatui::widgets::Borders::BOTTOM)
            .border_style(Style::default().fg(accent_color())),
    );
    frame.render_widget(header, area);
}

fn render_menu(frame: &mut Frame<'_>, area: Rect, app: &TuiApp) {
    let config = app.config();
    if body_direction(area.width, config.compact_layout()) == Direction::Horizontal {
        let columns = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(48), Constraint::Percentage(52)])
            .split(area);
        render_command_list(
            frame,
            columns[0],
            app.menu_items(),
            app.selected_index(),
            config,
        );
        render_command_detail(frame, columns[1], app.selected_item(), config);
    } else {
        let rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
            .split(area);
        render_command_list(
            frame,
            rows[0],
            app.menu_items(),
            app.selected_index(),
            config,
        );
        render_command_detail(frame, rows[1], app.selected_item(), config);
    }
}

fn render_command_list(
    frame: &mut Frame<'_>,
    area: Rect,
    menu_items: &[MenuItem],
    selected_index: usize,
    config: TuiConfig,
) {
    let rows = menu_items
        .iter()
        .enumerate()
        .map(|(index, (title, description, command))| {
            let selected = index == selected_index;
            let marker = if selected { "> " } else { "  " };
            let glyph = command_glyph(command, config.icon_mode());
            let (title_st, row_st) = if selected {
                (selected_style(), selected_row_style())
            } else {
                (primary_style(), surface_style())
            };
            ListItem::new(vec![
                Line::from(vec![
                    Span::styled(marker, selected_style()),
                    Span::styled(
                        format!("{glyph}  "),
                        if selected {
                            selected_style()
                        } else {
                            muted_style()
                        },
                    ),
                    Span::styled(*title, title_st),
                ]),
                Line::from(vec![
                    Span::raw("    "),
                    Span::styled(*description, if selected { row_st } else { muted_style() }),
                ]),
            ])
        })
        .collect::<Vec<_>>();

    frame.render_widget(List::new(rows).block(panel("Commands")), area);
}

fn render_command_detail(frame: &mut Frame<'_>, area: Rect, item: MenuItem, config: TuiConfig) {
    let (title, description, command) = item;
    let glyph = command_glyph(command, config.icon_mode());
    let detail = Paragraph::new(vec![
        Line::from(vec![
            Span::styled(format!("{glyph}  "), title_style()),
            Span::styled(title, title_style()),
        ]),
        Line::from(""),
        Line::from(Span::styled(description, primary_style())),
        Line::from(""),
        Line::from(vec![
            Span::styled("run    ", muted_style()),
            Span::styled(
                format!("multus {command}"),
                Style::default()
                    .fg(accent_color())
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled("mode   ", muted_style()),
            Span::styled(command_mode(command), surface_style()),
        ]),
        Line::from(vec![
            Span::styled("note   ", muted_style()),
            Span::styled(command_note(command), muted_style()),
        ]),
    ])
    .block(panel("Details"))
    .wrap(Wrap { trim: true });
    frame.render_widget(detail, area);
}

fn render_queue(frame: &mut Frame<'_>, area: Rect, queue: &FileQueue, config: TuiConfig) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(8),
            Constraint::Length(5),
        ])
        .split(area);

    render_queue_status(frame, rows[0], queue);
    if queue_layout(area.width) == Direction::Horizontal {
        let columns = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(66), Constraint::Percentage(34)])
            .split(rows[1]);
        render_queue_list(frame, columns[0], queue, config);
        render_queue_detail(frame, columns[1], queue);
    } else {
        render_queue_list(frame, rows[1], queue, config);
    }
    render_queue_actions(frame, rows[2], queue);
}

fn render_queue_status(frame: &mut Frame<'_>, area: Rect, queue: &FileQueue) {
    let invalid = queue.invalid_count();
    let count = if invalid == 0 {
        Span::styled(format!("{} files", queue.items().len()), selected_style())
    } else {
        Span::styled(
            format!("{} files, {invalid} invalid", queue.items().len()),
            error_style(),
        )
    };
    let input = if queue.input().is_empty() {
        "drop files here".to_string()
    } else {
        compact_pending_input(queue.input())
    };
    let status = Paragraph::new(vec![
        Line::from(vec![
            Span::styled(format!("{} queue", queue.command()), title_style()),
            Span::raw("  "),
            count,
            Span::raw("  "),
            Span::styled("quoted paths auto-add", muted_style()),
        ]),
        Line::from(vec![
            Span::styled("input    ", muted_style()),
            Span::styled(input, surface_style()),
        ]),
    ]);
    frame.render_widget(status, area);
}

fn render_queue_list(frame: &mut Frame<'_>, area: Rect, queue: &FileQueue, config: TuiConfig) {
    let icons = IconSet::for_mode(config.icon_mode());
    let rows = if queue.items().is_empty() {
        vec![ListItem::new(Line::from(Span::styled(
            "No files yet - drag or paste file paths here.",
            muted_style(),
        )))]
    } else {
        queue
            .items()
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let selected = index == queue.selected_index();
                let marker = if selected { "> " } else { "  " };
                let name_style = if selected {
                    selected_style()
                } else if !item.is_valid() {
                    error_style()
                } else {
                    primary_style()
                };
                let (badge, badge_style) = if item.is_valid() {
                    (" ok ", success_style())
                } else {
                    (" bad ", error_style())
                };

                ListItem::new(Line::from(vec![
                    Span::styled(marker, selected_style()),
                    Span::styled(format!("{:02} ", index + 1), muted_style()),
                    Span::styled(icons.file_for_path(item.full_path()), muted_style()),
                    Span::raw(" "),
                    Span::styled(item.display_name(), name_style),
                    Span::raw("  "),
                    Span::styled(badge, badge_style),
                ]))
            })
            .collect::<Vec<_>>()
    };
    frame.render_widget(List::new(rows).block(panel("Files")), area);
}

fn render_queue_detail(frame: &mut Frame<'_>, area: Rect, queue: &FileQueue) {
    let mut lines = Vec::new();
    if let Some(item) = queue.selected_item() {
        let (status, detail, style) = validation_display(item.validation());
        lines.extend([
            Line::from(Span::styled(item.display_name(), selected_style())),
            Line::from(""),
            Line::from(vec![
                Span::styled("path   ", muted_style()),
                Span::styled(item.full_path(), surface_style()),
            ]),
            Line::from(vec![
                Span::styled("state  ", muted_style()),
                Span::styled(status, style),
            ]),
            Line::from(Span::styled(detail, muted_style())),
        ]);
    } else {
        lines.push(Line::from(Span::styled(
            "Select a file to see its full path.",
            muted_style(),
        )));
    }
    frame.render_widget(
        Paragraph::new(lines)
            .block(panel("Selected"))
            .wrap(Wrap { trim: true }),
        area,
    );
}

fn render_queue_actions(frame: &mut Frame<'_>, area: Rect, queue: &FileQueue) {
    let selected = queue
        .selected_item()
        .map(|item| item.display_name())
        .unwrap_or("-");
    let actions = Paragraph::new(vec![
        Line::from(vec![
            Span::styled(" Alt+Up/Down ", key_style()),
            Span::styled(" move   ", muted_style()),
            Span::styled(" Ctrl+S ", key_style()),
            Span::styled(" sort   ", muted_style()),
            Span::styled(" Ctrl+R ", key_style()),
            Span::styled(" reset  ", muted_style()),
            Span::styled(" Del ", key_style()),
            Span::styled(" remove", muted_style()),
        ]),
        Line::from(vec![
            Span::styled("selected ", muted_style()),
            Span::styled(selected, surface_style()),
            Span::raw("   "),
            Span::styled(queue.message(), muted_style()),
        ]),
    ])
    .block(panel("Actions"))
    .wrap(Wrap { trim: true });
    frame.render_widget(actions, area);
}

fn render_form(frame: &mut Frame<'_>, area: Rect, form: &CommandForm) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(8), Constraint::Length(5)])
        .split(area);
    render_form_fields(frame, rows[0], form);
    render_form_detail(frame, rows[1], form);
}

fn render_form_fields(frame: &mut Frame<'_>, area: Rect, form: &CommandForm) {
    let rows = form
        .fields()
        .iter()
        .enumerate()
        .map(|(index, field)| {
            let selected = index == form.selected_index();
            let marker = if selected { "> " } else { "  " };
            let label_style = if selected {
                selected_style()
            } else {
                primary_style()
            };
            let (badge, badge_style) = if field.required() {
                (" required ", title_style())
            } else {
                (" optional ", muted_style())
            };
            let value = if field.value().is_empty() {
                Span::styled("<empty>", muted_style())
            } else {
                Span::styled(field.display_value(), surface_style())
            };
            let cursor = if selected {
                Span::styled("|", selected_style())
            } else {
                Span::raw("")
            };

            ListItem::new(vec![
                Line::from(vec![
                    Span::styled(marker, selected_style()),
                    Span::styled(field.label(), label_style),
                    Span::styled(format!("  {badge}"), badge_style),
                ]),
                Line::from(vec![Span::raw("    "), value, cursor]),
            ])
        })
        .collect::<Vec<_>>();
    frame.render_widget(List::new(rows).block(panel("Form")), area);
}

fn render_form_detail(frame: &mut Frame<'_>, area: Rect, form: &CommandForm) {
    let style = if form.has_error() {
        error_style()
    } else {
        muted_style()
    };
    let current = form.fields().get(form.selected_index());
    let mut lines = vec![
        Line::from(vec![
            Span::styled("run    ", muted_style()),
            Span::styled(format!("multus {}", form.command()), selected_style()),
        ]),
        Line::from(Span::styled(form.message(), style)),
    ];
    if let Some(field) = current {
        lines.push(Line::from(vec![
            Span::styled("help   ", muted_style()),
            Span::styled(field.help(), surface_style()),
        ]));
    }
    frame.render_widget(
        Paragraph::new(lines)
            .block(panel(form.title()))
            .wrap(Wrap { trim: true }),
        area,
    );
}

fn validation_display(validation: &QueueItemValidation) -> (&str, &str, Style) {
    match validation {
        QueueItemValidation::Ready => ("ready", "File is valid for this command.", surface_style()),
        QueueItemValidation::Error(message) => ("invalid", message.as_str(), error_style()),
    }
}

fn compact_pending_input(value: &str) -> String {
    const MAX_CHARS: usize = 90;
    if value.chars().count() <= MAX_CHARS {
        return value.to_string();
    }

    let tail = value
        .chars()
        .rev()
        .take(MAX_CHARS)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<String>();
    format!("...{tail}")
}

fn body_direction(width: u16, compact_layout: bool) -> Direction {
    if !compact_layout && width >= COMPACT_WIDTH {
        Direction::Horizontal
    } else {
        Direction::Vertical
    }
}

fn queue_layout(width: u16) -> Direction {
    if width >= 118 {
        Direction::Horizontal
    } else {
        Direction::Vertical
    }
}

fn command_mode(command: &str) -> &'static str {
    match command {
        "merge" | "images-to-pdf" | "convert-image" => "batch",
        "update" | "uninstall" => "system",
        _ => "single file",
    }
}

fn command_note(command: &str) -> &'static str {
    match command {
        "merge" => "Review order before merging.",
        "images-to-pdf" | "convert-image" => "Review files before conversion.",
        "update" => "Installs the latest GitHub release binary.",
        "uninstall" => "Removes Multus from this machine.",
        _ => "Fill the form, then run.",
    }
}

fn render_footer(frame: &mut Frame<'_>, area: Rect, queue_active: bool, form_active: bool) {
    let line = if form_active {
        shortcut_line(&[
            ("Up/Down", "field"),
            ("Type", "edit"),
            ("Del", "clear"),
            ("Enter", "run"),
            ("Esc", "back"),
        ])
    } else if queue_active {
        shortcut_line(&[
            ("Up/Down", "move"),
            ("Enter", "run/add"),
            ("Del", "remove"),
            ("Esc", "back"),
            ("Ctrl+C", "quit"),
        ])
    } else {
        shortcut_line(&[("Up/Down", "move"), ("Enter", "open"), ("Esc/q", "quit")])
    };

    let footer = Paragraph::new(line).alignment(Alignment::Center).block(
        ratatui::widgets::Block::default()
            .borders(ratatui::widgets::Borders::TOP)
            .border_style(muted_style()),
    );
    frame.render_widget(footer, area);
}

fn shortcut_line(items: &[(&str, &str)]) -> Line<'static> {
    let mut spans = Vec::new();
    for (index, (key, label)) in items.iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw("  "));
        }
        spans.push(Span::styled(format!(" {key} "), key_style()));
        spans.push(Span::styled(format!(" {label}"), muted_style()));
    }
    Line::from(spans)
}

#[cfg(test)]
mod tests {
    use super::{body_direction, command_mode, queue_layout};
    use ratatui::layout::Direction;

    #[test]
    fn narrow_terminal_uses_vertical_body() {
        assert_eq!(body_direction(70, false), Direction::Vertical);
    }

    #[test]
    fn wide_terminal_uses_horizontal_body() {
        assert_eq!(body_direction(120, false), Direction::Horizontal);
    }

    #[test]
    fn compact_layout_forces_vertical_body() {
        assert_eq!(body_direction(120, true), Direction::Vertical);
    }

    #[test]
    fn queue_layout_uses_columns_only_on_wide_terminal() {
        assert_eq!(queue_layout(100), Direction::Vertical);
        assert_eq!(queue_layout(130), Direction::Horizontal);
    }

    #[test]
    fn merge_is_batch_workflow() {
        assert_eq!(command_mode("merge"), "batch");
    }

    #[test]
    fn pending_input_is_compacted_from_the_left() {
        let value = "x".repeat(140);

        assert!(super::compact_pending_input(&value).starts_with("..."));
    }
}
