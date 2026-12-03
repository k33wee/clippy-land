use super::*;
use cosmic::iced::core::keyboard::key::Named as NamedKey;

#[test]
fn named_keys_map_to_navigation_messages() {
    assert!(matches!(
        message_for_named_key(NamedKey::ArrowUp),
        Some(Message::KeyboardNavigateUp)
    ));
    assert!(matches!(
        message_for_named_key(NamedKey::ArrowDown),
        Some(Message::KeyboardNavigateDown)
    ));
    assert!(matches!(
        message_for_named_key(NamedKey::ArrowLeft),
        Some(Message::MoveFocusLeft)
    ));
    assert!(matches!(
        message_for_named_key(NamedKey::ArrowRight),
        Some(Message::MoveFocusRight)
    ));
    assert!(matches!(
        message_for_named_key(NamedKey::Enter),
        Some(Message::ActivateSelection)
    ));
    assert!(matches!(
        message_for_named_key(NamedKey::Escape),
        Some(Message::EscapePressed)
    ));
}

#[test]
fn unrelated_named_keys_produce_no_message() {
    assert!(message_for_named_key(NamedKey::Shift).is_none());
    assert!(message_for_named_key(NamedKey::Tab).is_none());
    assert!(message_for_named_key(NamedKey::Backspace).is_none());
    assert!(message_for_named_key(NamedKey::Home).is_none());
}

fn same_variant(actual: Option<Message>, expected: Message) -> bool {
    actual.is_some_and(|message| {
        std::mem::discriminant(&message) == std::mem::discriminant(&expected)
    })
}

#[test]
fn latin_vim_keys_map_case_insensitively() {
    for (key, up) in [('j', false), ('J', false), ('k', true), ('K', true)] {
        let expected = if up {
            Message::KeyboardNavigateUp
        } else {
            Message::KeyboardNavigateDown
        };
        assert!(same_variant(message_for_latin_key(key), expected), "{key}");
    }
    assert!(same_variant(
        message_for_latin_key('q'),
        Message::ClosePreview
    ));
    assert!(same_variant(
        message_for_latin_key('Q'),
        Message::ClosePreview
    ));
    assert!(same_variant(
        message_for_latin_key('h'),
        Message::MoveFocusLeft
    ));
    assert!(same_variant(
        message_for_latin_key('H'),
        Message::MoveFocusLeft
    ));
    assert!(same_variant(
        message_for_latin_key('l'),
        Message::MoveFocusRight
    ));
    assert!(same_variant(
        message_for_latin_key('L'),
        Message::MoveFocusRight
    ));
}

#[test]
fn newlines_activate_and_other_latin_keys_are_ignored() {
    assert!(same_variant(
        message_for_latin_key('\n'),
        Message::ActivateSelection
    ));
    assert!(same_variant(
        message_for_latin_key('\r'),
        Message::ActivateSelection
    ));
    assert!(message_for_latin_key('a').is_none());
    assert!(message_for_latin_key('Z').is_none());
    assert!(message_for_latin_key('0').is_none());
}
