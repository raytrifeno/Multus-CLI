use std::io::{self, Stdout};
use std::thread;
use std::time::Duration;

use crossterm::cursor::{Hide, Show};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Alignment, Constraint, Direction, Layout};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph, Wrap};

use crate::types::{PdfToolError, Result};
use crate::ui::banner::{brand_name, brand_tagline};
use crate::ui::tui::config::TuiConfig;
use crate::ui::tui::widgets::{
    error_style, muted_style, selected_style, surface_style, title_style,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProcessingState {
    Starting,
    Complete,
    Failed,
}

pub(crate) fn show_processing_status(command: &str, state: ProcessingState) -> Result<()> {
    let config = TuiConfig::from_env();
    let mut session = ProcessingSession::start(config)?;
    session.draw(command, state)?;
    thread::sleep(status_duration(state));
    session.restore();
    Ok(())
}

fn status_duration(state: ProcessingState) -> Duration {
    match state {
        ProcessingState::Starting => Duration::from_millis(450),
        ProcessingState::Complete | ProcessingState::Failed => Duration::from_millis(700),
    }
}

struct ProcessingSession {
    terminal: Terminal<CrosstermBackend<Stdout>>,
    config: TuiConfig,
    restored: bool,
}

impl ProcessingSession {
    fn start(config: TuiConfig) -> Result<Self> {
        enable_raw_mode()
            .map_err(|e| PdfToolError::new(format!("Failed to enable processing screen: {e}")))?;
        let mut stdout = io::stdout();
        if config.alternate_screen() {
            execute!(stdout, EnterAlternateScreen, Hide)
                .map_err(|e| PdfToolError::new(format!("Failed to open processing screen: {e}")))?;
        } else {
            execute!(stdout, Hide)
                .map_err(|e| PdfToolError::new(format!("Failed to open processing screen: {e}")))?;
        }

        let terminal = Terminal::new(CrosstermBackend::new(stdout))
            .map_err(|e| PdfToolError::new(format!("Failed to create processing terminal: {e}")))?;
        Ok(Self {
            terminal,
            config,
            restored: false,
        })
    }

    fn draw(&mut self, command: &str, state: ProcessingState) -> Result<()> {
        self.terminal
            .draw(|frame| {
                let area = frame.area();
                frame.render_widget(Clear, area);

                let (status, detail, style) = status_text(state);
                let body = Paragraph::new(vec![
                    Line::from(vec![
                        Span::styled(brand_name(), title_style()),
                        Span::styled("  ", muted_style()),
                        Span::styled(brand_tagline(), surface_style()),
                    ]),
                    Line::from(""),
                    Line::from(Span::styled(status, style)),
                    Line::from(vec![
                        Span::styled("Command  ", muted_style()),
                        Span::styled(command, selected_style()),
                    ]),
                    Line::from(""),
                    Line::from(Span::styled(detail, muted_style())),
                ])
                .alignment(Alignment::Center)
                .wrap(Wrap { trim: true });

                let rows = Layout::default()
                    .direction(Direction::Vertical)
                    .constraints([
                        Constraint::Percentage(38),
                        Constraint::Length(7),
                        Constraint::Percentage(38),
                    ])
                    .split(area);
                frame.render_widget(body, rows[1]);
            })
            .map_err(|e| PdfToolError::new(format!("Failed to draw processing screen: {e}")))?;
        Ok(())
    }

    fn restore(&mut self) {
        if self.restored {
            return;
        }

        let _ = disable_raw_mode();
        if self.config.alternate_screen() {
            let _ = execute!(self.terminal.backend_mut(), Show, LeaveAlternateScreen);
        } else {
            let _ = execute!(self.terminal.backend_mut(), Show);
            println!();
        }
        let _ = self.terminal.show_cursor();
        self.restored = true;
    }
}

impl Drop for ProcessingSession {
    fn drop(&mut self) {
        self.restore();
    }
}

fn status_text(state: ProcessingState) -> (&'static str, &'static str, ratatui::style::Style) {
    match state {
        ProcessingState::Starting => (
            "RUNNING",
            "Multus will continue in the normal terminal output so file paths and results stay readable.",
            selected_style(),
        ),
        ProcessingState::Complete => (
            "COMPLETE",
            "Workflow finished. Returning to the command menu.",
            selected_style(),
        ),
        ProcessingState::Failed => (
            "FAILED",
            "Workflow stopped with an error. Check the terminal output for details.",
            error_style(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::{ProcessingState, status_duration, status_text};

    #[test]
    fn start_screen_uses_short_duration() {
        assert!(status_duration(ProcessingState::Starting).as_millis() <= 500);
    }

    #[test]
    fn failed_state_uses_failed_label() {
        let (label, _, _) = status_text(ProcessingState::Failed);

        assert_eq!(label, "FAILED");
    }
}
