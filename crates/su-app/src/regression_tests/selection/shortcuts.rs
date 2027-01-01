use super::{HeadlessHarness, primary, select, selected};
use mirui::input::event::input::KeyModifiers;
use mirui::prelude::PhysicalKey::*;

#[test]
fn formatting_shortcuts_keep_selected_text_when_the_desktop_also_commits_a_character() {
    let mut h = HeadlessHarness::editing("你好", 0);
    select(&mut h, 0, "你好".len());
    let control = KeyModifiers {
        control: true,
        ..Default::default()
    };
    let strike = KeyModifiers {
        shift: true,
        ..primary()
    };
    for (key, mods, text, expected) in [
        (KeyB, primary(), "b", "**你好**"),
        (KeyI, control, "i", "*你好*"),
        (KeyE, primary(), "e", "`你好`"),
        (KeyX, strike, "X", "~~你好~~"),
    ] {
        h.key_with_text(key, mods, text);
        assert_eq!(h.editor.edit_draft_text(), expected);
        assert_eq!(selected(&h), "你好");
        h.key_with_text(key, mods, text);
        assert_eq!(h.editor.edit_draft_text(), "你好");
        assert_eq!(selected(&h), "你好");
    }
}

#[test]
fn clipboard_and_history_shortcuts_only_apply_the_requested_edit() {
    let mut h = HeadlessHarness::editing("你好", 0);
    h.key_with_text(KeyA, primary(), "a");
    assert_eq!(selected(&h), "你好");
    h.key_with_text(KeyC, primary(), "c");
    assert_eq!(selected(&h), "你好");
    h.key_with_text(KeyX, primary(), "x");
    assert_eq!(h.editor.edit_draft_text(), "");
    h.key_with_text(KeyV, primary(), "v");
    assert_eq!(h.editor.edit_draft_text(), "你好");
    h.key_with_text(KeyZ, primary(), "z");
    assert_eq!(h.editor.edit_draft_text(), "");
    h.key_with_text(KeyY, primary(), "y");
    assert_eq!(h.editor.edit_draft_text(), "你好");
}

#[test]
fn global_shortcut_toggles_the_sidebar_and_keeps_the_selection() {
    let mut h = HeadlessHarness::editing("你好", 0);
    select(&mut h, 0, "你好".len());
    let open = h.prefs.sidebar_open();
    h.key_with_text(Backslash, KeyModifiers::PRIMARY, "\\");
    assert_ne!(h.prefs.sidebar_open(), open);
    assert_eq!(h.editor.edit_draft_text(), "你好");
    assert_eq!(selected(&h), "你好");
}

#[test]
fn shortcut_leaves_subsequent_typing_and_input_method_commits_intact() {
    let mut h = HeadlessHarness::editing("你好", 0);
    select(&mut h, 0, "你好".len());
    h.key(KeyB, primary());
    h.type_text("b");
    assert_eq!(h.editor.edit_draft_text(), "**b**");

    h.queue_key(KeyA, primary());
    h.key_with_text(KeyA, KeyModifiers::default(), "a");
    assert_eq!(h.editor.edit_draft_text(), "a");

    h.key_with_text(KeyA, primary(), "x");
    assert_eq!(h.editor.edit_draft_text(), "x");
    h.key_with_text(KeyA, primary(), "你");
    assert_eq!(h.editor.edit_draft_text(), "你");
    h.key_with_text(KeyA, primary(), "abc");
    assert_eq!(h.editor.edit_draft_text(), "abc");

    let session = h.app.backend.text_input.unwrap();
    h.queue_key(KeyA, primary());
    h.app.send_input(session.preedit("a", Some(1..1)));
    h.app.send_input(session.commit("a"));
    h.app.try_step().unwrap();
    assert_eq!(h.editor.edit_draft_text(), "a");
}

#[test]
fn navigation_and_altgr_leave_character_input_intact() {
    let mut h = HeadlessHarness::editing("你好", 0);
    h.key_with_text(ArrowLeft, primary(), "p");
    assert_eq!(h.editor.edit_draft_text(), "p你好");
    let altgr = KeyModifiers {
        control: true,
        alt: true,
        ..Default::default()
    };
    h.key_with_text(KeyB, altgr, "b");
    assert_eq!(h.editor.edit_draft_text(), "pb你好");
}
