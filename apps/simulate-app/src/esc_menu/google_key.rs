//! Zero-leakage Google 3D Tiles BYOK key buffer methods for [`EscMenu`].

use sim_maplibre::SecretString;

use super::{EscMenu, HubTab, WidgetId};

#[cfg(test)]
mod tests;

/// Upper bound on manually typed or pasted BYOK API keys.
const GOOGLE_KEY_MAX: usize = 256;

impl EscMenu {
    /// Whether keystrokes should go verbatim into the masked Google BYOK draft field.
    #[must_use]
    pub const fn google_key_editing(&self) -> bool {
        self.open
            && matches!(self.tab, HubTab::Flight)
            && matches!(self.focus, Some(WidgetId::GoogleKeyField))
    }

    /// Opens the Flight hub focused on the masked Google 3D Tiles BYOK key field so the
    /// operator can immediately type, paste (`Cmd+V` / `Ctrl+V`), and apply a key.
    #[cfg(any(not(target_arch = "wasm32"), test))]
    pub fn open_for_google_byok(&mut self) {
        self.open = true;
        self.tab = HubTab::Flight;
        self.focus = Some(WidgetId::GoogleKeyField);
        self.hovered = None;
    }

    /// Length of the unsaved BYOK draft buffer (never exposes any secret characters).
    #[must_use]
    pub fn google_key_draft_len(&self) -> usize {
        self.google_key_draft.char_count()
    }

    /// Replaces the draft buffer from a trimmed clipboard secret without logging or displaying it.
    pub fn replace_google_key_draft(&mut self, mut secret: SecretString) {
        self.google_key_draft.clear();
        while secret.char_count() > GOOGLE_KEY_MAX {
            if !secret.pop() {
                break;
            }
        }
        self.focus = Some(WidgetId::GoogleKeyField);
        if !secret.is_empty() {
            self.google_key_draft = secret;
        }
    }

    /// Moves and returns the drafted secret out of the menu, clearing the in-menu buffer.
    #[must_use]
    pub fn take_google_key_draft(&mut self) -> SecretString {
        std::mem::take(&mut self.google_key_draft)
    }

    /// Clears and zeroizes any drafted key bytes in the hub.
    pub fn clear_google_key_draft(&mut self) {
        self.google_key_draft.clear();
    }

    /// Returns a glyph-safe masked label describing the BYOK box without leaking characters.
    #[must_use]
    pub fn google_key_field_label(&self, active_applied: bool) -> String {
        let count = self.google_key_draft.char_count();
        if count > 0 {
            let shown = count.min(12);
            let mask: String = std::iter::repeat_n('X', shown).collect();
            format!("{mask} - {count} CHARS")
        } else if self.google_key_editing() {
            "TYPE KEY THEN APPLY".to_owned()
        } else if active_applied {
            "KEY ACTIVE IN MEMORY".to_owned()
        } else {
            "TYPE OR PASTE KEY".to_owned()
        }
    }

    pub(super) fn push_google_key_char(&mut self, ch: char) {
        if !ch.is_ascii_graphic() || self.google_key_draft.char_count() >= GOOGLE_KEY_MAX {
            return;
        }
        self.google_key_draft.push(ch);
    }

    pub(super) fn pop_google_key_char(&mut self) {
        let _ = self.google_key_draft.pop();
    }
}
