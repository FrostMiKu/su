use mirui::app::plugins::KeyStroke;
use mirui::input::event::input::{KEY_UNKNOWN, KeyModifiers, TextCommitted};
use mirui::prelude::*;
use mirui::ui::text_input::{CompositionStarted, TextInputCaret};

pub fn register<B: Surface, F: RendererFactory<B>>(app: &mut App<B, F>) {
    // Observe input before either PageEditor or MirUI's TextEditing handles it.
    app.add_resource(PendingShortcut::default());
    app.with_widget(shortcut_input::view());
}

pub(super) fn is_shortcut(mods: KeyModifiers) -> bool {
    (mods.meta || mods.control) && !mods.alt
}

// Desktop surfaces may deliver Key and TextCommitted for one press. Only the
// next commit to this field in the same input batch can be the shortcut echo.
#[derive(Default)]
struct PendingShortcut(Option<(Entity, Key)>);

#[event]
fn remember(node: entity!(), ev: event!(Key), pending: res!(mut PendingShortcut)) -> bool {
    pending.0 =
        (ev.pressed && is_shortcut(ev.modifiers.unwrap_or_default())).then_some((node, *ev));
    false
}

#[event]
fn filter_commit(
    node: entity!(),
    ev: event!(TextCommitted),
    pending: res!(mut PendingShortcut),
) -> bool {
    pending
        .0
        .take()
        .is_some_and(|(target, key)| target == node && matches_text(key, ev.text()))
}

fn matches_text(mut key: Key, text: &str) -> bool {
    let [byte] = text.as_bytes() else {
        return false;
    };
    // MirUI editing codes overlap ASCII (e.g. KEY_LEFT and 'P').
    if key.physical.is_some() {
        key.code = KEY_UNKNOWN;
    }
    let ch = char::from(*byte);
    let mods = key.modifiers.unwrap_or_default();
    let matches = |ch| KeyStroke::char(ch).with_modifiers(mods).matches(&key);
    matches(ch.to_ascii_lowercase())
        || matches(ch.to_ascii_uppercase())
        // KeyStroke maps letters, digits and space. The global shortcuts also use punctuation.
        || matches!(
            (key.physical, ch),
            (Some(PhysicalKey::Backslash), '\\' | '|') | (Some(PhysicalKey::Comma), ',' | '<')
        )
}

#[event]
fn composition_started(
    _node: entity!(),
    _ev: event!(CompositionStarted),
    pending: res!(mut PendingShortcut),
) {
    pending.0 = None;
}

#[system(order = Normal)]
fn finish_batch(pending: res!(mut PendingShortcut)) {
    pending.0 = None;
}

#[mirui::view(
    component = TextInputCaret,
    name = "ShortcutInput",
    input = (remember::callback(), filter_commit::callback(), composition_started::callback()),
    systems = [finish_batch::system()]
)]
fn shortcut_input() {}
