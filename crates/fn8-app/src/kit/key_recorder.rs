//! The key recorder (`KeyRecorder.svelte`, WP-MD1): a keycap and `Change`. While it listens,
//! the next key with its modifiers (Ctrl, Alt, Shift, Win) or a mouse side button becomes the
//! key, and the keycap shows the modifiers that are held so far. Esc ends the listening with
//! no change. The save key, the long key and the push-to-talk key of Settings use it.
//!
//! It is an entity: a section creates it once for each key and subscribes to its
//! [`KeyRecorderEvent`]. The section draws the buttons after `Change` (`Test`, `Off`) itself,
//! next to the recorder, while [`KeyRecorder::is_listening`] is false.
//!
//! # The keys
//!
//! The Svelte recorder listens on the whole window. This one listens on its own root, which
//! takes the focus when the listening starts and has the key context [`KEY_CAPTURE`]: no key
//! of the shell, of Settings or of the screen acts while it listens (`q`, `?`, Ctrl+, and Tab
//! included). A mouse side button counts anywhere in the window, as in the Svelte recorder.
//!
//! The focus leaves the root (a click on another control): the listening ends, because no key
//! reaches the recorder any more. A left press outside the root ends it too: GPUI tells no
//! focus out when the press is the one that brings the window back (the frame before it was
//! inactive). The window loses the focus: the listening goes on, as in the Svelte recorder,
//! and the next key after the window is back counts.
//!
//! # The map of the keys
//!
//! GPUI gives the name of a key (`f8`, `a`, `insert`) and the held modifiers, not the
//! Windows virtual-key code and not `KeyboardEvent.code`. [`key_vk`] maps the names to the
//! codes of the Svelte map (`codeToVk` of `format.ts`): F1 to F24, A to Z, 0 to 9, Insert and
//! Delete. GPUI 0.3.0 gives no key-down for PrintScreen, Scroll Lock and Pause
//! (`gpui_platform_windows` `events.rs` `parse_immutable` has no name for them, and
//! `MapVirtualKeyW` gives no character), so the recorder cannot hear them. With Shift held,
//! GPUI gives the shifted character of a digit (`!` for Shift+1) with no Shift:
//! [`key_vk`] maps the characters of a US layout back to the digit with Shift.

use fn8_types::config::{
    KeyChord, MOD_ALT, MOD_CTRL, MOD_SHIFT, MOD_WIN, VK_XBUTTON1, VK_XBUTTON2,
};
use fn8_view::format::held_mods_label;
use gpui::{
    Context, DispatchPhase, ElementId, EventEmitter, FocusHandle, InteractiveElement as _,
    IntoElement, KeyDownEvent, Modifiers, ModifiersChangedEvent, MouseButton, MouseDownEvent,
    NavigationDirection, ParentElement as _, Render, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, canvas, div,
    prelude::FluentBuilder as _, px,
};

use super::keycap::{Keycap, KeycapState};
use super::{Button, KEY_CAPTURE, child_id};

/// The virtual-key code of the GPUI key name `key`, and the modifier that the name holds
/// (Shift for the shifted character of a digit), or `None` for a key that the save key
/// cannot use (the Svelte recorder ignores it and keeps listening).
pub fn key_vk(key: &str) -> Option<(u16, u8)> {
    if let Some(number) = key.strip_prefix('f')
        && let Ok(n) = number.parse::<u16>()
    {
        return (1..=24).contains(&n).then(|| (0x6F + n, 0));
    }
    let mut chars = key.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        if c.is_ascii_alphabetic() {
            return Some((u16::from(c.to_ascii_uppercase() as u8), 0));
        }
        if c.is_ascii_digit() {
            return Some((u16::from(c as u8), 0));
        }
        // Shift+0 to Shift+9 of a US layout: GPUI gives the shifted character with no Shift.
        if let Some(digit) = ")!@#$%^&*(".find(c) {
            return Some((0x30 + digit as u16, MOD_SHIFT));
        }
        return None;
    }
    match key {
        "insert" => Some((0x2D, 0)),
        "delete" => Some((0x2E, 0)),
        _ => None,
    }
}

/// The virtual-key code of a mouse side button (`mouseButtonToVk`: Mouse 4 and Mouse 5),
/// else `None`.
pub fn mouse_button_vk(button: MouseButton) -> Option<u16> {
    match button {
        MouseButton::Navigate(NavigationDirection::Back) => Some(VK_XBUTTON1),
        MouseButton::Navigate(NavigationDirection::Forward) => Some(VK_XBUTTON2),
        _ => None,
    }
}

/// The name of a key that the UI needs (`reservedKeyName`): the info bar `Key not permitted`.
/// Esc is not in the list: it ends the listening.
pub fn reserved_key_name(key: &str) -> Option<&'static str> {
    match key {
        "enter" => Some("Enter"),
        "space" => Some("Space"),
        "tab" => Some("Tab"),
        _ => None,
    }
}

/// The modifier bits (`MOD_*`) of `modifiers` (`eventMods`).
pub fn mods_of(modifiers: &Modifiers) -> u8 {
    (if modifiers.control { MOD_CTRL } else { 0 })
        | (if modifiers.alt { MOD_ALT } else { 0 })
        | (if modifiers.shift { MOD_SHIFT } else { 0 })
        | (if modifiers.platform { MOD_WIN } else { 0 })
}

/// What a key recorder tells its section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyRecorderEvent {
    /// The listening started (`true`) or ended (`false`).
    Listening(bool),
    /// The user pressed a new key: the listening ended.
    Picked(KeyChord),
    /// The user pressed a key that the UI needs (`Enter`, `Space`, `Tab`): its name. The
    /// recorder keeps listening.
    Reserved(&'static str),
}

/// A keycap with `Change`, or `Cancel` while it listens. See the module doc.
pub struct KeyRecorder {
    id: SharedString,
    /// The key in the names of the buttons (`long key` gives `Change long key`); `None` for
    /// the first recorder of a page.
    name: Option<SharedString>,
    chord: KeyChord,
    listening: bool,
    /// The modifiers that are down while the recorder listens.
    held: u8,
    busy: bool,
    disabled: bool,
    /// The root: it has the focus while the recorder listens.
    focus: FocusHandle,
    /// The button `Change`: it gets the focus back after the listening.
    change: FocusHandle,
    _focus_out: Subscription,
}

impl EventEmitter<KeyRecorderEvent> for KeyRecorder {}

impl KeyRecorder {
    /// A recorder `id` that shows `chord` (`vk` 0: `Off`).
    pub fn new(
        id: impl Into<SharedString>,
        name: Option<&str>,
        chord: KeyChord,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle().tab_stop(false);
        // GPUI tells a focus out also when the window loses the focus: the listening goes on
        // then, as in the Svelte recorder.
        let focus_out = cx.on_focus_out(&focus, window, |this, _, window, cx| {
            if window.is_window_active() {
                this.listen(false, window, cx);
            }
        });
        Self {
            id: id.into(),
            name: name.map(|name| name.to_owned().into()),
            chord,
            listening: false,
            held: 0,
            busy: false,
            disabled: false,
            focus,
            change: cx.focus_handle(),
            _focus_out: focus_out,
        }
    }

    /// The recorder listens for a key.
    pub fn is_listening(&self) -> bool {
        self.listening
    }

    /// The key that the keycap shows when the recorder does not listen.
    pub fn set_key(&mut self, chord: KeyChord, cx: &mut Context<Self>) {
        if self.chord != chord {
            self.chord = chord;
            cx.notify();
        }
    }

    /// A key test runs: the keycap shows the listening look and `Change` is off.
    pub fn set_busy(&mut self, busy: bool, cx: &mut Context<Self>) {
        if self.busy != busy {
            self.busy = busy;
            cx.notify();
        }
    }

    /// The key has no effect now (push to talk while `Microphone` is off): the keycap is dim,
    /// `Change` is off, and a listening recorder stops.
    pub fn set_disabled(&mut self, disabled: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled == disabled {
            return;
        }
        self.disabled = disabled;
        if disabled {
            self.listen(false, window, cx);
        }
        cx.notify();
    }

    /// Start (`true`) or end the listening. A start takes the focus; an end gives it to
    /// `Change` when the recorder had it.
    pub fn listen(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if on && (self.busy || self.disabled) {
            return;
        }
        if self.listening == on {
            return;
        }
        self.listening = on;
        self.held = 0;
        if on {
            window.focus(&self.focus, cx);
        } else if self.focus.contains_focused(window, cx) {
            window.focus(&self.change, cx);
        }
        cx.emit(KeyRecorderEvent::Listening(on));
        cx.notify();
    }

    /// The text of the keycap: the held modifiers while it listens, `Off` with no key, else
    /// the name of the key.
    pub fn label(&self) -> String {
        if self.listening && self.held != 0 {
            held_mods_label(self.held)
        } else if self.chord.vk == 0 {
            "Off".to_owned()
        } else {
            self.chord.label()
        }
    }

    fn pick(&mut self, chord: KeyChord, window: &mut Window, cx: &mut Context<Self>) {
        self.listen(false, window, cx);
        cx.emit(KeyRecorderEvent::Picked(chord));
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.listening {
            return;
        }
        cx.stop_propagation();
        let key = event.keystroke.key.as_str();
        if key == "escape" {
            self.listen(false, window, cx);
            return;
        }
        if let Some(name) = reserved_key_name(key) {
            cx.emit(KeyRecorderEvent::Reserved(name));
            return;
        }
        if let Some((vk, extra)) = key_vk(key) {
            let mods = mods_of(&event.keystroke.modifiers) | extra;
            self.pick(KeyChord::new(vk, mods), window, cx);
        }
    }

    fn modifiers_changed(&mut self, event: &ModifiersChangedEvent, cx: &mut Context<Self>) {
        if !self.listening {
            return;
        }
        let held = mods_of(&event.modifiers);
        if held != self.held {
            self.held = held;
            cx.notify();
        }
    }

    fn name_of(&self, word: &str) -> Option<SharedString> {
        self.name
            .as_ref()
            .map(|name| format!("{word} {name}").into())
    }
}

impl Render for KeyRecorder {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let id = ElementId::Name(self.id.clone());
        let state = if self.listening || self.busy {
            KeycapState::Listening
        } else {
            KeycapState::Rest
        };
        let keycap = Keycap::new(child_id(&id, "keycap"), self.label())
            .state(state)
            .dim((self.chord.vk == 0 || self.disabled) && !self.listening);
        let this = cx.entity();
        let button = if self.listening {
            let mut cancel = Button::new(child_id(&id, "cancel"), "Cancel")
                .hint("Esc")
                .on_click(move |_, window, cx| {
                    this.update(cx, |recorder, cx| recorder.listen(false, window, cx));
                });
            if let Some(aria) = self.name_of("Cancel") {
                cancel = cancel.aria(aria);
            }
            cancel
        } else {
            let mut change = Button::new(child_id(&id, "change"), "Change")
                .with_focus(self.change.clone())
                .disabled(self.busy || self.disabled)
                .on_click(move |_, window, cx| {
                    this.update(cx, |recorder, cx| recorder.listen(true, window, cx));
                });
            if let Some(aria) = self.name_of("Change") {
                change = change.aria(aria);
            }
            change
        };
        // While the recorder listens, a mouse side button anywhere in the window (the capture
        // listener of `KeyRecorder.svelte` on the window), and a left press outside the root
        // ends the listening. The canvas covers the root, so its bounds are those of the root.
        let mouse = self.listening.then(|| {
            let this = cx.entity();
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                        if phase != DispatchPhase::Capture {
                            return;
                        }
                        if event.button == MouseButton::Left {
                            if !bounds.contains(&event.position) {
                                this.update(cx, |recorder, cx| recorder.listen(false, window, cx));
                            }
                            return;
                        }
                        let Some(vk) = mouse_button_vk(event.button) else {
                            return;
                        };
                        cx.stop_propagation();
                        let chord = KeyChord::new(vk, mods_of(&event.modifiers));
                        this.update(cx, |recorder, cx| {
                            if recorder.listening {
                                recorder.pick(chord, window, cx);
                            }
                        });
                    });
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full()
        });
        div()
            .id(id.clone())
            .role(Role::Group)
            .aria_label(self.name.clone().unwrap_or_else(|| "Key".into()))
            .track_focus(&self.focus)
            .when(self.listening, |el| el.key_context(KEY_CAPTURE))
            .on_key_down(cx.listener(|this, event, window, cx| this.key_down(event, window, cx)))
            .on_modifiers_changed(
                cx.listener(|this, event, _, cx| this.modifiers_changed(event, cx)),
            )
            .relative()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(keycap)
            .child(button)
            .children(mouse)
    }
}

