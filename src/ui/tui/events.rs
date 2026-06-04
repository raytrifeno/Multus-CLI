use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TuiEvent {
    MoveUp,
    MoveDown,
    MoveFirst,
    MoveLast,
    MoveItemUp,
    MoveItemDown,
    MoveItemFirst,
    MoveItemLast,
    SortNatural,
    ResetOrder,
    Select,
    Back,
    Backspace,
    Delete,
    ClearInput,
    Input(char),
    Quit,
    Resize,
    Ignored,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum TuiInputEvent {
    Control(TuiEvent),
    Paste(String),
    Mouse(MouseInput),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct MouseInput {
    pub(super) column: u16,
    pub(super) row: u16,
}

pub(super) fn map_event(event: Event) -> TuiInputEvent {
    match event {
        Event::Key(key) if key.kind == KeyEventKind::Press => {
            TuiInputEvent::Control(map_key_event(key))
        }
        Event::Paste(value) => TuiInputEvent::Paste(value),
        Event::Mouse(mouse) if is_selection_mouse_event(mouse.kind) => {
            TuiInputEvent::Mouse(MouseInput {
                column: mouse.column,
                row: mouse.row,
            })
        }
        Event::Resize(_, _) => TuiInputEvent::Control(TuiEvent::Resize),
        _ => TuiInputEvent::Control(TuiEvent::Ignored),
    }
}

fn is_selection_mouse_event(kind: MouseEventKind) -> bool {
    matches!(
        kind,
        MouseEventKind::Moved | MouseEventKind::Down(MouseButton::Left)
    )
}

fn map_key_event(key: KeyEvent) -> TuiEvent {
    match key.code {
        KeyCode::Up
            if key
                .modifiers
                .intersects(KeyModifiers::ALT | KeyModifiers::SHIFT) =>
        {
            TuiEvent::MoveItemUp
        }
        KeyCode::Down
            if key
                .modifiers
                .intersects(KeyModifiers::ALT | KeyModifiers::SHIFT) =>
        {
            TuiEvent::MoveItemDown
        }
        KeyCode::Home if key.modifiers.contains(KeyModifiers::CONTROL) => TuiEvent::MoveItemFirst,
        KeyCode::End if key.modifiers.contains(KeyModifiers::CONTROL) => TuiEvent::MoveItemLast,
        KeyCode::Up | KeyCode::Char('k') => TuiEvent::MoveUp,
        KeyCode::Down | KeyCode::Char('j') => TuiEvent::MoveDown,
        KeyCode::Home => TuiEvent::MoveFirst,
        KeyCode::End => TuiEvent::MoveLast,
        KeyCode::Enter => TuiEvent::Select,
        KeyCode::Esc => TuiEvent::Back,
        KeyCode::Backspace => TuiEvent::Backspace,
        KeyCode::Delete => TuiEvent::Delete,
        KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => TuiEvent::ClearInput,
        KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => TuiEvent::Quit,
        KeyCode::Char('s') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            TuiEvent::SortNatural
        }
        KeyCode::Char('r') if key.modifiers.contains(KeyModifiers::CONTROL) => TuiEvent::ResetOrder,
        KeyCode::Char(ch) => TuiEvent::Input(ch),
        _ => TuiEvent::Ignored,
    }
}

#[cfg(test)]
mod tests {
    use super::{TuiEvent, TuiInputEvent, map_event};
    use crossterm::event::{
        Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseEvent, MouseEventKind,
    };

    fn key(code: KeyCode) -> Event {
        Event::Key(KeyEvent::new(code, KeyModifiers::empty()))
    }

    #[test]
    fn enter_selects_item() {
        assert_eq!(
            map_event(key(KeyCode::Enter)),
            TuiInputEvent::Control(TuiEvent::Select)
        );
    }

    #[test]
    fn home_selects_first_item() {
        assert_eq!(
            map_event(key(KeyCode::Home)),
            TuiInputEvent::Control(TuiEvent::MoveFirst)
        );
    }

    #[test]
    fn release_key_is_ignored() {
        let mut key = KeyEvent::new(KeyCode::Enter, KeyModifiers::empty());
        key.kind = KeyEventKind::Release;
        let event = Event::Key(key);

        assert_eq!(map_event(event), TuiInputEvent::Control(TuiEvent::Ignored));
    }

    #[test]
    fn paste_maps_to_paste_input_event() {
        assert_eq!(
            map_event(Event::Paste("a.pdf".to_string())),
            TuiInputEvent::Paste("a.pdf".to_string())
        );
    }

    #[test]
    fn alt_up_moves_item_up() {
        assert_eq!(
            map_event(Event::Key(KeyEvent::new(KeyCode::Up, KeyModifiers::ALT))),
            TuiInputEvent::Control(TuiEvent::MoveItemUp)
        );
    }

    #[test]
    fn control_home_moves_item_first() {
        assert_eq!(
            map_event(Event::Key(KeyEvent::new(
                KeyCode::Home,
                KeyModifiers::CONTROL
            ))),
            TuiInputEvent::Control(TuiEvent::MoveItemFirst)
        );
    }

    #[test]
    fn mouse_move_maps_to_mouse_input() {
        assert_eq!(
            map_event(Event::Mouse(MouseEvent {
                kind: MouseEventKind::Moved,
                column: 4,
                row: 7,
                modifiers: KeyModifiers::empty(),
            })),
            TuiInputEvent::Mouse(super::MouseInput { column: 4, row: 7 })
        );
    }
}
