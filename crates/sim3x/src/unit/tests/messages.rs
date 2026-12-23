//! The messages of the system.

use super::crew::Crew;
use crate::unit::Key;
use crate::unit::act::{Act, Popup, Tool};

const LOST: &str = "Lost Satellite Reception";

fn unread(crew: &Crew) -> Vec<&str> {
    let messages = crew.flier.suite.alerts.messages.iter();
    let new = messages.filter(|message| !message.seen);
    new.map(|message| message.text.as_str()).collect()
}

#[test]
fn a_message_calls_the_crew_until_it_is_read_and_goes_with_its_cause() {
    let mut crew = Crew::aboard();
    let open = Act::Open(Popup::Messages);
    assert!(!unread(&crew).contains(&LOST));
    crew.flier.gps = false;
    crew.pass(2.0);
    assert!(unread(&crew).contains(&LOST));
    crew.tap(&open);
    assert_eq!(crew.lettered(LOST), 1);
    crew.key(Key::Back);
    assert_eq!((crew.top(), unread(&crew)), (None, Vec::new()));
    // It has been read, but the signal is still lost.
    crew.tap(&open);
    assert_eq!(crew.lettered(LOST), 1);
    crew.flier.gps = true;
    crew.pass(2.0);
    assert_eq!(crew.lettered(LOST), 0);
}

#[test]
fn the_messages_are_among_the_tools() {
    let mut crew = Crew::aboard();
    crew.flier.fault = |sensed| sensed.demonstration = true;
    crew.pass(1.0);
    crew.key(Key::Menu);
    crew.key(Key::Menu);
    crew.tap(&Act::Open(Popup::Tool(Tool::More)));
    crew.tap(&Act::Open(Popup::Messages));
    assert_eq!(crew.top(), Some(&Popup::Messages));
    assert_eq!(crew.lettered("Demo Mode - Do not use for navigation"), 1);
}
