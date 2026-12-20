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
//! # The stored key
//!
//! fn8 listens for a Windows virtual key (`fn8_input` reads `RAWKEYBOARD.VKey`). GPUI gives
//! the name of a key (`f8`, `a`, `&`) and the held modifiers, not the virtual key. The name of
//! a character key depends on the layout: Numpad 5 is `5`, Shift+6 of a German layout is `&`
//! with no Shift, and a letter of a Cyrillic layout is a Cyrillic letter. So the recorder reads
//! the key state of Windows ([`KeyState`]) at the key event: the stored key is the virtual key
//! that is down ([`down_vk`]), and Shift comes from the key state too. GPUI names F1 to F24,
//! Insert and Delete by their virtual key on each layout: these keep the name.
//!
//! The keys that the Svelte recorder accepts (`codeToVk` of `format.ts`) are the accepted
//! keys: F1 to F24, A to Z, 0 to 9, Insert, Delete, PrintScreen, Scroll Lock and Pause. The
//! numpad keys and the other character keys are ignored, as in Svelte. One difference: Svelte
//! stores the key of the US layout at the place of the key (`KeyboardEvent.code`), this one
//! the virtual key, which fn8 hears. They differ for the letters that a layout moves (Y and Z
//! of a German layout, A, Q, W, Z and M of a French layout): there Svelte stores a key that
//! fn8 does not hear for the key that the user pressed. Numpad 0 and Numpad `.` with NumLock
//! off are Insert and Delete for Windows and for fn8: they are stored so.
//!
//! A second character key that is down (a key that the user holds, a fast roll of 2 keys)
//! makes the press unsure. The recorder then stores a key only when the name of the press is
//! that key itself (`w`, `5`); a shifted character or a letter of another script is ignored,
//! and the user presses again. It never stores a key from a guess.
//!
//! GPUI 0.3.0 gives no key-down for PrintScreen, Scroll Lock and Pause (`gpui_platform_windows`
//! `events.rs` `parse_immutable` has no name for them, and `MapVirtualKeyW` gives no
//! character). So while the recorder listens and the window is active, and only then, a timer
//! reads the state of these 3 keys each [`POLL`]. The timer asks for no frame, and it stops
//! with the listening and while the window is not active.
//!
//! The test platform of GPUI has no Windows keyboard: there, with no [`KeyState`] of the
//! test, [`key_vk`] maps the names of a US layout to the keys, and the timer does not run.

use std::rc::Rc;
use std::time::Duration;

use fn8_types::config::{
    KeyChord, MOD_ALT, MOD_CTRL, MOD_SHIFT, MOD_WIN, VK_XBUTTON1, VK_XBUTTON2,
};
use fn8_view::format::held_mods_label;
use gpui::{
    App, Context, DispatchPhase, ElementId, EventEmitter, FocusHandle, Global,
    InteractiveElement as _, IntoElement, KeyDownEvent, Modifiers, ModifiersChangedEvent,
    MouseButton, MouseDownEvent, NavigationDirection, ParentElement as _, Render, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, canvas,
    div, prelude::FluentBuilder as _, px,
};

use super::keycap::{Keycap, KeycapState};
use super::{Button, KEY_CAPTURE, child_id};

/// The time between 2 reads of PrintScreen, Scroll Lock and Pause while the recorder listens.
pub const POLL: Duration = Duration::from_millis(20);

/// The key state that the recorders of an app read: `true` while the Windows virtual key of
/// the argument is down. A test sets this global to say which physical keys are down. With no
/// global, the recorder reads Windows, except on the test platform of GPUI (module doc).
#[derive(Clone)]
pub struct KeyState(pub Rc<dyn Fn(u16) -> bool>);

impl Global for KeyState {}

/// The id of the keyboard layout of the test platform of GPUI 0.3.0 (`TestKeyboardLayout`).
const TEST_LAYOUT: &str = "zed.keyboard.example";

/// The key state for a recorder that starts to listen: the global [`KeyState`], else Windows,
/// else `None` (the test platform, or no Windows).
fn key_state(cx: &App) -> Option<KeyState> {
    if let Some(state) = cx.try_global::<KeyState>() {
        return Some(state.clone());
    }
    if cfg!(windows) && cx.keyboard_layout().id() != TEST_LAYOUT {
        return Some(KeyState(Rc::new(windows_key_down)));
    }
    None
}

/// The key `vk` is down. A key of a key message: the key state of the thread, which is the
/// state at the message that GPUI handles now (a key that goes down after that message does
/// not count). PrintScreen, Scroll Lock and Pause send no key-down message that GPUI passes
/// on: the keyboard now, or a press since the last read (a tap shorter than [`POLL`]).
#[cfg(windows)]
fn windows_key_down(vk: u16) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetKeyState};
    let polled = POLLED_KEYS.iter().any(|&(read, _)| read == vk);
    let code = i32::from(vk);
    // SAFETY: both calls only read the key state of the calling thread and of the keyboard;
    // they take no pointer.
    unsafe {
        if polled {
            (GetAsyncKeyState(code) as u16 & 0x8001) != 0
        } else {
            GetKeyState(code) < 0
        }
    }
}

#[cfg(not(windows))]
fn windows_key_down(_vk: u16) -> bool {
    false
}

const VK_SHIFT: u16 = 0x10;
const VK_CONTROL: u16 = 0x11;
const VK_MENU: u16 = 0x12;
const VK_LWIN: u16 = 0x5B;
const VK_RWIN: u16 = 0x5C;

/// The keys that GPUI gives no key-down for, read by the timer: the key that is down, and the
/// key that the recorder stores (Ctrl+Pause is `VK_CANCEL`; Svelte stores Pause with Ctrl).
const POLLED_KEYS: [(u16, u16); 4] = [(0x2C, 0x2C), (0x91, 0x91), (0x13, 0x13), (0x03, 0x13)];

/// The keys that can give a GPUI name of 1 character: 0 to 9, A to Z (the accepted keys), the
/// numpad keys and the OEM keys (ignored).
fn character_keys() -> impl Iterator<Item = u16> {
    (0x30..=0x39)
        .chain(0x41..=0x5A)
        .chain(0x60..=0x6F)
        .chain(0xBA..=0xC2)
        .chain(0xDB..=0xDF)
        .chain(0xE1..=0xE4)
}

/// 0 to 9 or A to Z.
fn accepted_character_key(vk: u16) -> bool {
    (0x30..=0x39).contains(&vk) || (0x41..=0x5A).contains(&vk)
}

/// The virtual key that the recorder stores for the GPUI key name `key` when `down` tells the
/// keys that are down, or `None` for a key that the save key cannot use (ignored).
///
/// F1 to F24, Insert and Delete come from the name. For a name of 1 character, the stored key
/// is the character key that is down. When several are down (a key that the user holds, a
/// roll of 2 keys), only a name that is its own key (a letter or a digit of a US layout, with
/// no Shift in the name) picks one of them; each other press is ignored.
pub fn down_vk(key: &str, down: &dyn Fn(u16) -> bool) -> Option<u16> {
    let mut chars = key.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else {
        return key_vk(key).map(|(vk, _)| vk);
    };
    // `VK_CANCEL` (Ctrl+Pause, Ctrl+Scroll Lock) has a control character as its name: it is
    // no character key. The timer takes it.
    if c.is_control() {
        return None;
    }
    let mut pressed = character_keys().filter(|&vk| down(vk));
    let first = pressed.next()?;
    let Some(second) = pressed.next() else {
        return accepted_character_key(first).then_some(first);
    };
    let (named, 0) = key_vk(key)? else {
        return None;
    };
    (named == first || named == second || pressed.any(|vk| vk == named)).then_some(named)
}

/// The modifier bits (`MOD_*`) that `down` tells.
fn down_mods(down: &dyn Fn(u16) -> bool) -> u8 {
    (if down(VK_CONTROL) { MOD_CTRL } else { 0 })
        | (if down(VK_MENU) { MOD_ALT } else { 0 })
        | (if down(VK_SHIFT) { MOD_SHIFT } else { 0 })
        | (if down(VK_LWIN) || down(VK_RWIN) {
            MOD_WIN
        } else {
            0
        })
}

/// The virtual-key code of the GPUI key name `key` on a US layout, and the modifier that the
/// name holds (Shift for the shifted character of a digit), or `None` for a key that the save
/// key cannot use (the Svelte recorder ignores it and keeps listening). The recorder uses it
/// for F1 to F24, Insert and Delete, and on the test platform of GPUI (module doc).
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
    /// The key state while the recorder listens (`None`: the test platform with no
    /// [`KeyState`]); `None` while it does not listen.
    key_state: Option<KeyState>,
    /// The timer of PrintScreen, Scroll Lock and Pause while the recorder listens.
    poll: Option<Task<()>>,
    busy: bool,
    disabled: bool,
    /// The root: it has the focus while the recorder listens.
    focus: FocusHandle,
    /// The button `Change`: it gets the focus back after the listening.
    change: FocusHandle,
    _focus_out: Subscription,
    _activation: Subscription,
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
        // The timer of the 3 keys runs only in an active window.
        let activation =
            cx.observe_window_activation(window, |this, window, cx| this.sync_poll(window, cx));
        Self {
            id: id.into(),
            name: name.map(|name| name.to_owned().into()),
            chord,
            listening: false,
            held: 0,
            key_state: None,
            poll: None,
            busy: false,
            disabled: false,
            focus,
            change: cx.focus_handle(),
            _focus_out: focus_out,
            _activation: activation,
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
            self.key_state = key_state(cx);
            self.sync_poll(window, cx);
            window.focus(&self.focus, cx);
        } else {
            self.key_state = None;
            self.poll = None;
            if self.focus.contains_focused(window, cx) {
                window.focus(&self.change, cx);
            }
        }
        cx.emit(KeyRecorderEvent::Listening(on));
        cx.notify();
    }

    /// The timer of PrintScreen, Scroll Lock and Pause runs while the recorder listens with a
    /// key state in an active window, and only then (no timer wakes the app while the user is
    /// in a game).
    fn sync_poll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(KeyState(down)) = self
            .key_state
            .clone()
            .filter(|_| self.listening && window.is_window_active())
        else {
            self.poll = None;
            return;
        };
        if self.poll.is_some() {
            return;
        }
        // A press of before this start does not count: 1 read forgets it.
        for (read, _) in POLLED_KEYS {
            down(read);
        }
        self.poll = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL).await;
                let go_on = this.update_in(cx, |this, window, cx| this.poll(window, cx));
                if !go_on.unwrap_or(false) {
                    break;
                }
            }
        }));
    }

    /// 1 read of PrintScreen, Scroll Lock and Pause; `false` when the timer must stop. A key
    /// counts only while the window is active, as a key-down of the Svelte window.
    fn poll(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(KeyState(down)) = self.key_state.clone().filter(|_| self.listening) else {
            return false;
        };
        if !window.is_window_active() {
            return true;
        }
        let Some(&(_, vk)) = POLLED_KEYS.iter().find(|(read, _)| down(*read)) else {
            return true;
        };
        self.pick(KeyChord::new(vk, down_mods(&*down)), window, cx);
        false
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
        let mods = mods_of(&event.keystroke.modifiers);
        let chord = match &self.key_state {
            // GPUI drops Shift from the shifted character of a digit: the key state has it.
            Some(KeyState(down)) => down_vk(key, &**down).map(|vk| {
                let shift = if down(VK_SHIFT) { MOD_SHIFT } else { 0 };
                KeyChord::new(vk, mods | shift)
            }),
            None => key_vk(key).map(|(vk, extra)| KeyChord::new(vk, mods | extra)),
        };
        if let Some(chord) = chord {
            self.pick(chord, window, cx);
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
