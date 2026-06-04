use crossterm::cursor::{Hide, Show};
use crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
};
use crossterm::execute;
use crossterm::terminal::{
    Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::layout::Rect;
use std::io::{self, Stdout};

use crate::cli::MenuItem;
use crate::types::{PdfToolError, Result};
use crate::ui::tui::config::TuiConfig;
use crate::ui::tui::events::{MouseInput, TuiEvent, TuiInputEvent, map_event};
use crate::ui::tui::file_queue::{FileQueue, is_batch_command};
use crate::ui::tui::forms::CommandForm;
use crate::ui::tui::screens;

pub(crate) fn run_tui(
    menu_items: &[MenuItem],
    version_line: String,
) -> Result<Option<Vec<String>>> {
    let config = TuiConfig::from_env();
    let mut terminal = TerminalSession::start(config)?;
    let mut app = TuiApp::new(menu_items.to_vec(), version_line, config);
    let result = app.run(terminal.terminal_mut());
    terminal.restore();
    result
}

const HEADER_HEIGHT: u16 = 5;
const FOOTER_HEIGHT: u16 = 3;
const QUEUE_INPUT_HEIGHT: u16 = 5;
const QUEUE_ACTION_HEIGHT: u16 = 3;
const QUEUE_DETAIL_HEIGHT: u16 = 8;
const BORDER_SIZE: u16 = 1;

pub(crate) struct TuiApp {
    menu_items: Vec<MenuItem>,
    selected_index: usize,
    version_line: String,
    screen: ActiveScreen,
    config: TuiConfig,
}

impl TuiApp {
    fn new(menu_items: Vec<MenuItem>, version_line: String, config: TuiConfig) -> Self {
        Self {
            menu_items,
            selected_index: 0,
            version_line,
            screen: ActiveScreen::MainMenu,
            config,
        }
    }

    pub(super) fn run(
        &mut self,
        terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    ) -> Result<Option<Vec<String>>> {
        loop {
            terminal
                .draw(|frame| screens::render(frame, self))
                .map_err(|e| PdfToolError::new(format!("Failed to draw TUI: {e}")))?;

            let event = event::read()
                .map_err(|e| PdfToolError::new(format!("Failed to read TUI input: {e}")))?;
            match map_event(event) {
                TuiInputEvent::Control(event) => {
                    if let Some(result) = self.handle_control_event(event) {
                        return Ok(result);
                    }
                }
                TuiInputEvent::Paste(value) => self.handle_paste(&value),
                TuiInputEvent::Mouse(input) if self.config.mouse_enabled() => {
                    let size = terminal
                        .size()
                        .map_err(|e| PdfToolError::new(format!("Failed to read TUI size: {e}")))?;
                    let area = Rect::new(0, 0, size.width, size.height);
                    self.handle_mouse(input, area);
                }
                TuiInputEvent::Mouse(_) => {}
            }
        }
    }

    pub(super) fn menu_items(&self) -> &[MenuItem] {
        &self.menu_items
    }

    pub(super) fn selected_index(&self) -> usize {
        self.selected_index
    }

    pub(super) fn command_count(&self) -> usize {
        self.menu_items.len()
    }

    pub(super) fn selected_item(&self) -> MenuItem {
        self.menu_items
            .get(self.selected_index)
            .copied()
            .unwrap_or(("No command", "No command is available.", "help"))
    }

    pub(super) fn version_line(&self) -> &str {
        &self.version_line
    }

    pub(super) fn active_queue(&self) -> Option<&FileQueue> {
        match &self.screen {
            ActiveScreen::FileQueue(queue) => Some(queue),
            ActiveScreen::MainMenu | ActiveScreen::CommandForm(_) => None,
        }
    }

    pub(super) fn active_form(&self) -> Option<&CommandForm> {
        match &self.screen {
            ActiveScreen::CommandForm(form) => Some(form),
            ActiveScreen::MainMenu | ActiveScreen::FileQueue(_) => None,
        }
    }

    pub(super) fn config(&self) -> TuiConfig {
        self.config
    }

    fn handle_control_event(&mut self, event: TuiEvent) -> Option<Option<Vec<String>>> {
        match &mut self.screen {
            ActiveScreen::MainMenu => self.handle_main_menu_event(event),
            ActiveScreen::FileQueue(queue) => {
                if event == TuiEvent::Back {
                    self.screen = ActiveScreen::MainMenu;
                    None
                } else {
                    let result = Self::handle_file_queue_event(queue, event);
                    self.open_form_or_return(result)
                }
            }
            ActiveScreen::CommandForm(form) => {
                if event == TuiEvent::Back {
                    self.screen = ActiveScreen::MainMenu;
                    None
                } else {
                    Self::handle_command_form_event(form, event)
                }
            }
        }
    }

    fn handle_main_menu_event(&mut self, event: TuiEvent) -> Option<Option<Vec<String>>> {
        match event {
            TuiEvent::MoveUp => self.select_previous(),
            TuiEvent::MoveDown => self.select_next(),
            TuiEvent::MoveFirst => self.select_first(),
            TuiEvent::MoveLast => self.select_last(),
            TuiEvent::Select => {
                let command = self.selected_item().2;
                if is_batch_command(command) {
                    self.screen = ActiveScreen::FileQueue(FileQueue::new(command));
                } else if let Some(form) = CommandForm::for_command(command) {
                    self.screen = ActiveScreen::CommandForm(form);
                } else {
                    return Some(Some(vec![command.to_string()]));
                }
            }
            TuiEvent::Input('q') | TuiEvent::Back | TuiEvent::Quit => return Some(None),
            TuiEvent::Resize
            | TuiEvent::Ignored
            | TuiEvent::Backspace
            | TuiEvent::Delete
            | TuiEvent::ClearInput
            | TuiEvent::MoveItemUp
            | TuiEvent::MoveItemDown
            | TuiEvent::MoveItemFirst
            | TuiEvent::MoveItemLast
            | TuiEvent::SortNatural
            | TuiEvent::ResetOrder
            | TuiEvent::Input(_) => {}
        }
        None
    }

    fn open_form_or_return(
        &mut self,
        result: Option<Option<Vec<String>>>,
    ) -> Option<Option<Vec<String>>> {
        match result {
            Some(Some(args)) => {
                if let Some(form) = CommandForm::from_base_args(args.clone()) {
                    self.screen = ActiveScreen::CommandForm(form);
                    None
                } else {
                    Some(Some(args))
                }
            }
            other => other,
        }
    }

    fn handle_command_form_event(
        form: &mut CommandForm,
        event: TuiEvent,
    ) -> Option<Option<Vec<String>>> {
        match event {
            TuiEvent::MoveUp => form.select_previous(),
            TuiEvent::MoveDown => form.select_next(),
            TuiEvent::MoveFirst => form.select_first(),
            TuiEvent::MoveLast => form.select_last(),
            TuiEvent::Select => {
                if let Some(args) = form.submit() {
                    return Some(Some(args));
                }
            }
            TuiEvent::Quit => return Some(None),
            TuiEvent::Backspace => form.backspace(),
            TuiEvent::Delete | TuiEvent::ClearInput => form.clear_current(),
            TuiEvent::Input(ch) => form.push_char(ch),
            TuiEvent::Back
            | TuiEvent::Resize
            | TuiEvent::Ignored
            | TuiEvent::MoveItemUp
            | TuiEvent::MoveItemDown
            | TuiEvent::MoveItemFirst
            | TuiEvent::MoveItemLast
            | TuiEvent::SortNatural
            | TuiEvent::ResetOrder => {}
        }
        None
    }

    fn handle_file_queue_event(
        queue: &mut FileQueue,
        event: TuiEvent,
    ) -> Option<Option<Vec<String>>> {
        match event {
            TuiEvent::MoveUp => queue.select_previous(),
            TuiEvent::MoveDown => queue.select_next(),
            TuiEvent::MoveFirst => queue.select_first(),
            TuiEvent::MoveLast => queue.select_last(),
            TuiEvent::MoveItemUp => queue.move_selected_up(),
            TuiEvent::MoveItemDown => queue.move_selected_down(),
            TuiEvent::MoveItemFirst => queue.move_selected_first(),
            TuiEvent::MoveItemLast => queue.move_selected_last(),
            TuiEvent::SortNatural => queue.sort_natural(),
            TuiEvent::ResetOrder => queue.reset_order(),
            TuiEvent::Select => {
                if queue.input().trim().is_empty() {
                    if let Some(args) = queue.continue_args() {
                        return Some(Some(args));
                    }
                } else {
                    queue.commit_input();
                }
            }
            TuiEvent::Quit => return Some(None),
            TuiEvent::Backspace => queue.backspace(),
            TuiEvent::Delete => queue.remove_selected(),
            TuiEvent::ClearInput => queue.clear_input(),
            TuiEvent::Input(ch) => queue.push_char(ch),
            TuiEvent::Back | TuiEvent::Resize | TuiEvent::Ignored => {}
        }
        None
    }

    fn handle_paste(&mut self, value: &str) {
        match &mut self.screen {
            ActiveScreen::FileQueue(queue) => queue.paste(value),
            ActiveScreen::CommandForm(form) => form.paste(value),
            ActiveScreen::MainMenu => {}
        }
    }

    fn handle_mouse(&mut self, input: MouseInput, area: Rect) {
        if input.column >= area.width {
            return;
        }

        if let ActiveScreen::FileQueue(queue) = &mut self.screen
            && let Some(index) = queue_index_at(input.row, area)
        {
            queue.select_index(index);
        }
    }

    fn select_previous(&mut self) {
        if self.menu_items.is_empty() {
            return;
        }

        if self.selected_index == 0 {
            self.selected_index = self.menu_items.len() - 1;
        } else {
            self.selected_index -= 1;
        }
    }

    fn select_next(&mut self) {
        if self.menu_items.is_empty() {
            return;
        }

        self.selected_index = (self.selected_index + 1) % self.menu_items.len();
    }

    fn select_first(&mut self) {
        if !self.menu_items.is_empty() {
            self.selected_index = 0;
        }
    }

    fn select_last(&mut self) {
        if !self.menu_items.is_empty() {
            self.selected_index = self.menu_items.len() - 1;
        }
    }
}

#[derive(Debug, Clone)]
pub(super) enum ActiveScreen {
    MainMenu,
    FileQueue(FileQueue),
    CommandForm(CommandForm),
}

struct TerminalSession {
    terminal: Terminal<CrosstermBackend<Stdout>>,
    config: TuiConfig,
    restored: bool,
}

impl TerminalSession {
    fn start(config: TuiConfig) -> Result<Self> {
        enable_raw_mode()
            .map_err(|e| PdfToolError::new(format!("Failed to enable raw mode: {e}")))?;
        let mut stdout = io::stdout();
        if config.alternate_screen() {
            execute!(stdout, EnterAlternateScreen)
                .map_err(|e| PdfToolError::new(format!("Failed to initialize TUI: {e}")))?;
        } else {
            execute!(stdout, Clear(ClearType::All))
                .map_err(|e| PdfToolError::new(format!("Failed to clear terminal: {e}")))?;
        }
        execute!(stdout, Hide, EnableBracketedPaste)
            .map_err(|e| PdfToolError::new(format!("Failed to initialize TUI: {e}")))?;
        if config.mouse_enabled() {
            execute!(stdout, EnableMouseCapture)
                .map_err(|e| PdfToolError::new(format!("Failed to enable mouse capture: {e}")))?;
        }

        let backend = CrosstermBackend::new(stdout);
        let terminal = Terminal::new(backend)
            .map_err(|e| PdfToolError::new(format!("Failed to create TUI terminal: {e}")))?;

        Ok(Self {
            terminal,
            config,
            restored: false,
        })
    }

    fn terminal_mut(&mut self) -> &mut Terminal<CrosstermBackend<Stdout>> {
        &mut self.terminal
    }

    fn restore(&mut self) {
        if self.restored {
            return;
        }

        let _ = disable_raw_mode();
        let _ = execute!(self.terminal.backend_mut(), DisableBracketedPaste);
        if self.config.mouse_enabled() {
            let _ = execute!(self.terminal.backend_mut(), DisableMouseCapture);
        }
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

fn queue_index_at(row: u16, area: Rect) -> Option<usize> {
    let body_height = area
        .height
        .saturating_sub(HEADER_HEIGHT)
        .saturating_sub(FOOTER_HEIGHT);
    let list_height = body_height
        .saturating_sub(QUEUE_INPUT_HEIGHT)
        .saturating_sub(QUEUE_ACTION_HEIGHT)
        .saturating_sub(QUEUE_DETAIL_HEIGHT);

    if list_height <= BORDER_SIZE * 2 {
        return None;
    }

    let list_top = HEADER_HEIGHT + QUEUE_INPUT_HEIGHT;
    let content_top = list_top + BORDER_SIZE;
    let content_bottom = list_top + list_height - BORDER_SIZE;

    if row < content_top || row >= content_bottom {
        return None;
    }

    Some((row - content_top) as usize)
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        self.restore();
    }
}

#[cfg(test)]
mod tests {
    use super::TuiApp;
    use super::TuiConfig;
    use super::queue_index_at;
    use crate::ui::tui::events::TuiEvent;
    use ratatui::layout::Rect;

    const ITEMS: [(&str, &str, &str); 2] = [
        ("Split pages", "Select pages from one PDF", "split"),
        ("Merge files", "Combine PDFs", "merge"),
    ];

    fn test_app() -> TuiApp {
        TuiApp::new(
            ITEMS.to_vec(),
            "Version current: v1.0.2".to_string(),
            TuiConfig::from_env(),
        )
    }

    #[test]
    fn select_next_wraps_to_first_item() {
        let mut app = test_app();

        app.select_next();
        app.select_next();

        assert_eq!(app.selected_index(), 0);
    }

    #[test]
    fn select_previous_wraps_to_last_item() {
        let mut app = test_app();

        app.select_previous();

        assert_eq!(app.selected_index(), 1);
    }

    #[test]
    fn select_first_and_last_update_selection() {
        let mut app = test_app();

        app.select_last();
        assert_eq!(app.selected_index(), 1);

        app.select_first();
        assert_eq!(app.selected_index(), 0);
    }

    #[test]
    fn selecting_batch_command_opens_queue_screen() {
        let mut app = test_app();
        app.select_next();

        let result = app.handle_main_menu_event(TuiEvent::Select);

        assert!(result.is_none());
        assert!(app.active_queue().is_some());
    }

    #[test]
    fn queue_mouse_row_maps_to_queue_index() {
        let area = Rect::new(0, 0, 120, 40);

        assert_eq!(queue_index_at(11, area), Some(0));
        assert_eq!(queue_index_at(12, area), Some(1));
    }
}
