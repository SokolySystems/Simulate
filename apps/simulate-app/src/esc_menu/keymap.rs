//! Keyboard keys the open hub understands.

use winit::event::{ElementState, KeyEvent};
use winit::keyboard::{KeyCode, PhysicalKey};

use super::{HubTab, MenuInput};

/// Maps a key press to a hub input: `Escape` always, the rest only while the hub is open.
/// `shift` selects `Shift+Tab`, and `exact_text` accepts all non-whitespace printable ASCII
/// characters (`'!'..='~'`, preserving case, `-`, and `_`) for secret/key entry.
#[must_use]
pub fn menu_input_for_key_in_text(
    event: &KeyEvent,
    menu_open: bool,
    shift: bool,
    exact_text: bool,
) -> Option<MenuInput> {
    if event.state != ElementState::Pressed {
        return None;
    }
    let PhysicalKey::Code(code) = event.physical_key else {
        return None;
    };
    if code == KeyCode::Escape {
        return (!event.repeat).then_some(MenuInput::Toggle);
    }
    if !menu_open {
        return None;
    }
    if code == KeyCode::Tab {
        return (!event.repeat).then_some(if shift {
            MenuInput::PrevTab
        } else {
            MenuInput::NextTab
        });
    }
    if exact_text
        && let Some(ch) = event.text.as_ref().and_then(|t| t.chars().next())
        && ch.is_ascii_graphic()
    {
        return Some(MenuInput::Char(ch));
    }
    menu_input_for_code(code, event.repeat).or_else(|| {
        let ch = event.text.as_ref()?.chars().next()?;
        if exact_text {
            ch.is_ascii_graphic().then_some(MenuInput::Char(ch))
        } else {
            (ch.is_ascii_alphanumeric() || ch == ' ').then_some(MenuInput::Char(ch))
        }
    })
}

/// The open-hub input bound to `code`; `Enter` and tab jumps never auto-repeat. Letters
/// are left to the search box, so only the arrows navigate.
#[must_use]
pub fn menu_input_for_code(code: KeyCode, repeat: bool) -> Option<MenuInput> {
    match code {
        KeyCode::ArrowUp => Some(MenuInput::Up),
        KeyCode::ArrowDown => Some(MenuInput::Down),
        KeyCode::ArrowLeft => Some(MenuInput::Left),
        KeyCode::ArrowRight => Some(MenuInput::Right),
        KeyCode::Backspace => Some(MenuInput::Backspace),
        KeyCode::PageUp => Some(MenuInput::Scroll(-4)),
        KeyCode::PageDown => Some(MenuInput::Scroll(4)),
        KeyCode::Enter | KeyCode::NumpadEnter => (!repeat).then_some(MenuInput::Confirm),
        KeyCode::F1 => (!repeat).then_some(MenuInput::Tab(HubTab::Flight)),
        KeyCode::F2 => (!repeat).then_some(MenuInput::Tab(HubTab::Hangar)),
        KeyCode::F3 => (!repeat).then_some(MenuInput::Tab(HubTab::World)),
        KeyCode::F4 => (!repeat).then_some(MenuInput::Tab(HubTab::Scenarios)),
        KeyCode::F5 => (!repeat).then_some(MenuInput::Tab(HubTab::Controls)),
        KeyCode::F6 => (!repeat).then_some(MenuInput::Tab(HubTab::Weather)),
        KeyCode::Escape => (!repeat).then_some(MenuInput::Toggle),
        _ => None,
    }
}
