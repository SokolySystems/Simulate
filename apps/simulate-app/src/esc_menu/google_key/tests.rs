use sim_maplibre::SecretString;

use crate::esc_menu::tests::{Hub, catalog, status};
use crate::esc_menu::{HubTab, MenuCommand, MenuInput, MenuOutcome, WidgetId};

#[test]
fn google_byok_field_masks_secret_preserves_chars_and_clears() {
    let mut hub = Hub::opened();
    assert_eq!(hub.menu.tab(), HubTab::Flight);
    assert_eq!(hub.click(WidgetId::GoogleKeyField), MenuOutcome::Idle);
    assert!(hub.menu.google_key_editing());

    let fake_secret = "AIzaSy-Demo_Key_987";
    for ch in fake_secret.chars() {
        assert_eq!(hub.input(MenuInput::Char(ch)), MenuOutcome::Idle);
    }
    assert_eq!(hub.menu.google_key_draft_len(), fake_secret.len());

    let view = hub.view();
    let label = &view
        .find(WidgetId::GoogleKeyField)
        .expect("GoogleKeyField")
        .label;
    assert!(label.contains("19 CHARS"), "unexpected label {label:?}");
    assert!(!label.contains("AIZA"), "label leaked prefix: {label:?}");
    assert!(!label.contains("DEMO"), "label leaked body: {label:?}");
    assert!(!label.contains("987"), "label leaked suffix: {label:?}");
    let debug_str = format!("{:?}", hub.menu);
    assert!(
        !debug_str.contains("AIza") && !debug_str.contains("987"),
        "Debug leaked key material"
    );

    assert_eq!(hub.input(MenuInput::Backspace), MenuOutcome::Idle);
    assert_eq!(hub.menu.google_key_draft_len(), fake_secret.len() - 1);

    assert_eq!(
        hub.input(MenuInput::Confirm),
        MenuOutcome::Command(MenuCommand::ApplyGoogleKey)
    );
    let taken = hub.menu.take_google_key_draft();
    assert_eq!(taken.char_count(), fake_secret.len() - 1);
    assert_eq!(hub.menu.google_key_draft_len(), 0);
}

#[test]
fn google_byok_buttons_and_pasted_secret_redact_cleanly() {
    let mut hub = Hub::opened();
    assert_eq!(
        hub.click(WidgetId::GoogleKeyPaste),
        MenuOutcome::Command(MenuCommand::PasteGoogleKey)
    );
    hub.menu
        .replace_google_key_draft(SecretString::new("Secret-Token_1234"));
    assert_eq!(hub.menu.google_key_draft_len(), 17);
    assert_eq!(
        hub.click(WidgetId::GoogleKeyApply),
        MenuOutcome::Command(MenuCommand::ApplyGoogleKey)
    );
    assert_eq!(
        hub.click(WidgetId::GoogleKeyClear),
        MenuOutcome::Command(MenuCommand::ClearGoogleKey)
    );
    hub.status = status();
    hub.status.google_key_active = true;
    let view = hub.view();
    let field = view.find(WidgetId::GoogleKeyField).expect("field");
    assert!(!field.clipped);
    assert!(!field.label.contains("1234"));
}

#[test]
fn open_for_google_byok_focuses_masked_field_and_shows_dev_env_hint() {
    let mut hub = Hub {
        menu: crate::esc_menu::EscMenu::default(),
        catalog: catalog(),
        status: status(),
    };
    assert!(!hub.menu.is_open());
    hub.status.google_key_active = false;
    hub.menu.open_for_google_byok();
    assert!(hub.menu.is_open());
    assert_eq!(hub.menu.tab(), HubTab::Flight);
    assert!(hub.menu.google_key_editing());

    let view = hub.view();
    let labels: Vec<&str> = view.labels().iter().map(|l| l.text.as_str()).collect();
    assert!(
        labels.iter().any(|l| l.contains("BYOK KEY NOT SET")),
        "expected unset BYOK status in {labels:?}"
    );
    assert!(
        labels
            .iter()
            .any(|l| l.contains("SIMULATE-GOOGLE-3DTILES-KEY") || l.contains("SIMULATE")),
        "expected dev env reminder in {labels:?}"
    );

    assert_eq!(hub.input(MenuInput::Char('A')), MenuOutcome::Idle);
    assert_eq!(
        hub.input(MenuInput::Confirm),
        MenuOutcome::Command(MenuCommand::ApplyGoogleKey)
    );
}
