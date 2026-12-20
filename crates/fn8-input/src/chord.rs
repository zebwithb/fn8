//! The matcher of the key chords of fn8 (WP-MD1): the save key, the long key and the mark key
//! (WP-MD6), each a key with modifiers or a mouse side button, and the push-to-talk key
//! (WP-MD5), whose key-down and key-up both count. Pure code: the Raw Input thread feeds it one key transition at a
//! time, and the tests feed it made-up transitions.

use fn8_types::config::{
    KeyChord, MOD_ALT, MOD_CTRL, MOD_SHIFT, MOD_WIN, VK_XBUTTON1, VK_XBUTTON2,
};

use crate::raw_input::RawKeyEvent;

/// `RI_MOUSE_BUTTON_4_DOWN` of `WinUser.h`: the first side button (`VK_XBUTTON1`) went down.
const RI_MOUSE_BUTTON_4_DOWN: u16 = 0x0040;
/// `RI_MOUSE_BUTTON_4_UP` of `WinUser.h`.
const RI_MOUSE_BUTTON_4_UP: u16 = 0x0080;
/// `RI_MOUSE_BUTTON_5_DOWN` of `WinUser.h`: the second side button (`VK_XBUTTON2`) went down.
const RI_MOUSE_BUTTON_5_DOWN: u16 = 0x0100;
/// `RI_MOUSE_BUTTON_5_UP` of `WinUser.h`.
const RI_MOUSE_BUTTON_5_UP: u16 = 0x0200;

/// The side-button transitions of one `RAWMOUSE.usButtonFlags`, in the order of the table.
const MOUSE_BUTTONS: [(u16, u16, bool); 4] = [
    (RI_MOUSE_BUTTON_4_DOWN, VK_XBUTTON1, true),
    (RI_MOUSE_BUTTON_4_UP, VK_XBUTTON1, false),
    (RI_MOUSE_BUTTON_5_DOWN, VK_XBUTTON2, true),
    (RI_MOUSE_BUTTON_5_UP, VK_XBUTTON2, false),
];

/// Every side-button flag of `RAWMOUSE.usButtonFlags`.
const SIDE_BUTTON_FLAGS: u16 =
    RI_MOUSE_BUTTON_4_DOWN | RI_MOUSE_BUTTON_4_UP | RI_MOUSE_BUTTON_5_DOWN | RI_MOUSE_BUTTON_5_UP;

/// The side-button transitions in the `usButtonFlags` of one `RAWMOUSE` record, as key
/// events of [`VK_XBUTTON1`] and [`VK_XBUTTON2`]. A move or a wheel record gives none. One
/// record can hold more than one transition.
pub fn parse_mouse_buttons(button_flags: u16) -> impl Iterator<Item = RawKeyEvent> {
    MOUSE_BUTTONS
        .into_iter()
        .filter(move |&(flag, _, _)| button_flags & flag != 0)
        .map(|(_, vk, down)| {
            if down {
                RawKeyEvent::Down {
                    vk,
                    make_code: 0,
                    e0: false,
                    e1: false,
                }
            } else {
                RawKeyEvent::Up {
                    vk,
                    make_code: 0,
                    e0: false,
                    e1: false,
                }
            }
        })
}

/// Which key of fn8 a press belongs to, or which edge of the push-to-talk key a transition is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyRole {
    /// The save key (`hotkey.save_vk`): saves the last `clip.seconds`.
    Save,
    /// The long key (`hotkey.long_vk`): saves the last `clip.long_seconds`.
    Long,
    /// The push-to-talk key (`audio.push_to_talk_vk`) went down: the microphone opens.
    TalkDown,
    /// The push-to-talk key went up (or [`ChordMatcher::check_talk`] found it up): the
    /// microphone closes.
    TalkUp,
    /// The mark key (`hotkey.bookmark_vk`, WP-MD6): marks the moment for the next saves.
    Bookmark,
}

/// The roles of the pressed keys in the order of [`HotkeyKeys::presses`]: when 2 keys match
/// one key-down, the earlier role wins.
const PRESS_ROLES: [KeyRole; 3] = [KeyRole::Save, KeyRole::Long, KeyRole::Bookmark];

/// The keys that the listener watches: the save key, and the long key, the push-to-talk key
/// and the mark key when they are set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HotkeyKeys {
    /// The save key.
    pub save: KeyChord,
    /// The long key, or `None`.
    pub long: Option<KeyChord>,
    /// The push-to-talk key, or `None`. The matcher ignores it while it is a modifier key or
    /// its main key is the main key of another key ([`HotkeyKeys::talk_key`]): one key-down
    /// would else both save (or mark) and open the microphone.
    pub talk: Option<KeyChord>,
    /// The mark key, or `None`. The matcher ignores a modifier key ([`HotkeyKeys::bookmark_key`]).
    pub bookmark: Option<KeyChord>,
}

/// The bits of one chord in [`HotkeyKeys::pack`]: the virtual-key code (8 bits: Windows codes
/// are 1 to 254) and the modifiers (4 bits, [`fn8_types::config::MOD_ALL`]). 4 chords take 48
/// bits of one `AtomicU64`, so the listener reads its keys without a lock.
const PACKED_CHORD_BITS: u32 = 12;

impl HotkeyKeys {
    /// True when a key of the set is a mouse side button: only then the listener reads the
    /// mouse (each mouse move costs a message).
    pub fn uses_mouse(&self) -> bool {
        self.presses()
            .iter()
            .flatten()
            .chain(self.talk_key().as_ref())
            .any(KeyChord::is_mouse)
    }

    /// The keys of a press in the order of [`PRESS_ROLES`]: the save key, the long key and the
    /// mark key ([`HotkeyKeys::bookmark_key`]).
    fn presses(&self) -> [Option<KeyChord>; 3] {
        [Some(self.save), self.long, self.bookmark_key()]
    }

    /// The mark key that the matcher watches: `bookmark`, unless it is a modifier key (Ctrl,
    /// Alt, Shift, Win alone).
    pub fn bookmark_key(&self) -> Option<KeyChord> {
        self.bookmark
            .filter(|mark| mark.vk != 0 && side_bit(mark.vk, 0, false).is_none())
    }

    /// The push-to-talk key that the matcher watches: `talk`, unless it is a modifier key or
    /// its main key is the main key of the save key, the long key or the mark key (the
    /// settings refuse that as `Same key`).
    pub fn talk_key(&self) -> Option<KeyChord> {
        self.talk.filter(|talk| {
            talk.vk != 0
                && side_bit(talk.vk, 0, false).is_none()
                && self.presses().iter().flatten().all(|key| key.vk != talk.vk)
        })
    }

    /// The set as one number, for an atomic store: 4 chords of [`PACKED_CHORD_BITS`] (save,
    /// long, talk, bookmark). A key code above 255 is no Windows key: it packs as no key.
    pub(crate) fn pack(self) -> u64 {
        let one = |chord: Option<KeyChord>| {
            chord.map_or(0, |chord| match u8::try_from(chord.vk) {
                Ok(vk) => u64::from(vk) | (u64::from(chord.mods & 0xF) << 8),
                Err(_) => 0,
            })
        };
        [Some(self.save), self.long, self.talk, self.bookmark]
            .into_iter()
            .enumerate()
            .fold(0, |packed, (i, chord)| {
                packed | (one(chord) << (PACKED_CHORD_BITS * i as u32))
            })
    }

    /// The set of [`HotkeyKeys::pack`].
    pub(crate) fn unpack(packed: u64) -> HotkeyKeys {
        let one = |i: u32| {
            let bits = packed >> (PACKED_CHORD_BITS * i);
            KeyChord::new((bits & 0xFF) as u16, ((bits >> 8) & 0xF) as u8)
        };
        let set = |chord: KeyChord| (chord.vk != 0).then_some(chord);
        HotkeyKeys {
            save: one(0),
            long: set(one(1)),
            talk: set(one(2)),
            bookmark: set(one(3)),
        }
    }
}

/// The modifier keys, each side on its own bit: Left Ctrl, Right Ctrl, Left Alt, Right Alt,
/// Left Shift, Right Shift, Left Win, Right Win. A modifier counts as down while one of its
/// 2 keys is down.
const SIDES: [u8; 4] = [MOD_CTRL, MOD_ALT, MOD_SHIFT, MOD_WIN];

/// The virtual-key codes of the 8 modifier keys in the bit order of
/// [`ChordMatcher::sync_sides`]: bit `i` is the key `SIDE_VKS[i]` (Left Ctrl, Right Ctrl,
/// Left Alt, Right Alt, Left Shift, Right Shift, Left Win, Right Win).
pub const SIDE_VKS: [u16; 8] = [0xA2, 0xA3, 0xA4, 0xA5, 0xA0, 0xA1, 0x5B, 0x5C];

/// Scan code of Right Shift (Left Shift is 0x2A). Raw Input gives both as `VK_SHIFT`.
const RIGHT_SHIFT_MAKE_CODE: u16 = 0x36;

/// The bit of the modifier key of one key event in the side set ([`SIDES`]: bit `2 * i` is
/// the left key of modifier `i`, bit `2 * i + 1` the right key), or `None` for a key that is
/// no modifier. Raw Input gives `VK_CONTROL`, `VK_MENU` and `VK_SHIFT`; the side comes from
/// the E0 prefix (Ctrl, Alt) or the scan code (Shift). The side codes (`VK_LCONTROL` ...)
/// are read too.
fn side_bit(vk: u16, make_code: u16, e0: bool) -> Option<u8> {
    let (modifier, right) = match vk {
        0x11 => (0, e0),
        0xA2 => (0, false),
        0xA3 => (0, true),
        0x12 => (1, e0),
        0xA4 => (1, false),
        0xA5 => (1, true),
        0x10 => (2, make_code == RIGHT_SHIFT_MAKE_CODE),
        0xA0 => (2, false),
        0xA1 => (2, true),
        0x5B => (3, false),
        0x5C => (3, true),
        _ => return None,
    };
    Some(1 << (2 * modifier + u8::from(right)))
}

/// Finds the presses of the save key, the long key and the mark key, and the edges of the
/// push-to-talk key, in a stream of key transitions.
///
/// A chord triggers on the key-down of its main key while exactly its modifiers are down.
/// One exception keeps a key without modifiers (the default `F8`) working as before: it also
/// triggers while other modifiers are down (a game key such as Shift to run), unless another
/// key on the same main key matches those modifiers exactly (save `F8` and long `Ctrl+F8`).
/// When 2 keys match, the earlier of save, long, mark wins. Auto-repeat of a held key never
/// triggers again; the next press after its key-up does.
///
/// The push-to-talk key is held, not pressed: [`KeyRole::TalkDown`] at the key-down of its
/// main key (with exactly its modifiers, or with any modifiers when it has none, so Shift to
/// run does not block the voice), and [`KeyRole::TalkUp`] at the key-up of that main key. A
/// modifier that goes up meanwhile does not close it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChordMatcher {
    keys: HotkeyKeys,
    /// The modifier keys that are down, one bit for each side ([`side_bit`]).
    sides: u8,
    /// The time in ms of the last key-down of each side (the bit order of `sides`), for
    /// [`ChordMatcher::sync_sides`].
    side_downs: [u64; 8],
    /// The main key of each pressed key (the order of [`PRESS_ROLES`]) is down.
    held: [bool; 3],
    /// The push-to-talk key is held: [`KeyRole::TalkDown`] came, [`KeyRole::TalkUp`] did not.
    talk_down: bool,
    /// An auto-repeat key-down of the held push-to-talk key came since the last
    /// [`ChordMatcher::check_talk`].
    talk_fresh: bool,
}

/// A modifier key-down younger than this stays down at [`ChordMatcher::sync_sides`], even
/// when the key state says it is up: an instant chord (a macro that sends Ctrl down, F8 down,
/// F8 up, Ctrl up at once) ends before the listener reads the key state. Two late reads stay
/// possible while the listener pauses for a batch of mouse records (up to 16 ms): a modifier
/// pressed just after the main key reads as down, and a modifier held over 1 s and released
/// just after the main key-down reads as up. Both change the result only when 2 keys of fn8
/// share one main key (`F8` and `Ctrl+F8`).
const FRESH_SIDE_MS: u64 = 1_000;

impl ChordMatcher {
    /// A matcher of `keys` with no key down.
    pub const fn new(keys: HotkeyKeys) -> ChordMatcher {
        ChordMatcher {
            keys,
            sides: 0,
            side_downs: [0; 8],
            held: [false; 3],
            talk_down: false,
            talk_fresh: false,
        }
    }

    /// The keys that the matcher watches.
    pub const fn keys(&self) -> HotkeyKeys {
        self.keys
    }

    /// True while the push-to-talk key is held (between [`KeyRole::TalkDown`] and
    /// [`KeyRole::TalkUp`]). The listener runs its 1 s check ([`ChordMatcher::check_talk`])
    /// only then.
    pub const fn talk_held(&self) -> bool {
        self.talk_down
    }

    /// Watches `keys` from now on. The held state of a main key that changed is cleared; the
    /// modifiers stay as they are. A new push-to-talk key starts up. Returns
    /// [`KeyRole::TalkUp`] when the change ends a held push-to-talk key, so the owner of the
    /// gate never keeps a stale key-down.
    pub fn set_keys(&mut self, keys: HotkeyKeys) -> Option<KeyRole> {
        for (held, (old, new)) in self
            .held
            .iter_mut()
            .zip(self.keys.presses().into_iter().zip(keys.presses()))
        {
            if old != new {
                *held = false;
            }
        }
        let mut ended = None;
        if keys.talk_key() != self.keys.talk_key() {
            if std::mem::take(&mut self.talk_down) {
                ended = Some(KeyRole::TalkUp);
            }
            self.talk_fresh = false;
        }
        self.keys = keys;
        ended
    }

    /// The modifiers that are down now (`MOD_*` bits).
    pub fn mods(&self) -> u8 {
        SIDES
            .iter()
            .enumerate()
            .filter(|&(i, _)| self.sides & (0b11 << (2 * i)) != 0)
            .fold(0, |mods, (_, &bit)| mods | bit)
    }

    /// Takes the modifier keys that are down now (`down`, bit `i` = [`SIDE_VKS`]`[i]`) at the
    /// time `now_ms`. A key-up that Raw Input never delivers (Win+L, Ctrl+Alt+Del, a UAC
    /// prompt, an elevated window) would else leave a modifier down for good. A modifier whose
    /// key-down came less than 1 s ago stays down: the key state is read later than the
    /// events, so a fast chord can already be over when it is read.
    pub fn sync_sides(&mut self, down: u8, now_ms: u64) {
        let fresh = (0..8)
            .filter(|&i| now_ms.saturating_sub(self.side_downs[i]) < FRESH_SIDE_MS)
            .fold(0u8, |bits, i| bits | (1 << i));
        self.sides = down | (self.sides & fresh);
    }

    /// True for the key-down of a watched main key (the save key, the long key, the mark key,
    /// or the push-to-talk key while it is up): only then the modifiers matter, so only then
    /// the listener reads their true state.
    pub fn watches_press(&self, event: &RawKeyEvent) -> bool {
        match *event {
            RawKeyEvent::Down { vk, .. } => {
                self.keys
                    .presses()
                    .iter()
                    .flatten()
                    .any(|chord| chord.vk == vk)
                    || (!self.talk_down && self.keys.talk_key().is_some_and(|chord| chord.vk == vk))
            }
            RawKeyEvent::Up { .. } => false,
        }
    }

    /// The stuck-key check of the push-to-talk key, every 1 s while it is held. A key-up that
    /// Raw Input never delivers (focus to a secure desktop: Ctrl+Alt+Del, Win+L, a UAC
    /// prompt) must not leave the microphone open. `key_down`: the key state now
    /// (`GetAsyncKeyState` of the main key). Returns [`KeyRole::TalkUp`] when no auto-repeat
    /// of the key came since the last check and the key state says up (a held keyboard key
    /// repeats; a held mouse button reads as down). So a lost key-up closes within 1 to 2 s.
    pub fn check_talk(&mut self, key_down: bool) -> Option<KeyRole> {
        if !self.talk_down {
            return None;
        }
        if std::mem::take(&mut self.talk_fresh) || key_down {
            return None;
        }
        self.talk_down = false;
        Some(KeyRole::TalkUp)
    }

    /// [`ChordMatcher::feed`] at `now_ms`, after [`ChordMatcher::sync_sides`] with
    /// `read_sides()` when the event is the key-down of a watched main key.
    pub fn feed_synced(
        &mut self,
        event: RawKeyEvent,
        now_ms: u64,
        read_sides: &mut impl FnMut() -> u8,
    ) -> Option<KeyRole> {
        if self.watches_press(&event) {
            self.sync_sides(read_sides(), now_ms);
        }
        self.feed(event, now_ms)
    }

    /// Feeds the `usButtonFlags` of one `RAWMOUSE` record at `now_ms`
    /// ([`ChordMatcher::feed_synced`] for each side-button transition) and gives each role
    /// that fires to `fired`, in the order of the transitions. One record can hold 2
    /// transitions of 2 keys of fn8 (Mouse 4 up and Mouse 5 down in one report): both reach
    /// `fired`. A record without a side-button transition (a move, a wheel step, another
    /// button) returns at once.
    pub fn feed_mouse(
        &mut self,
        button_flags: u16,
        now_ms: u64,
        read_sides: &mut impl FnMut() -> u8,
        fired: &mut impl FnMut(KeyRole),
    ) {
        if button_flags & SIDE_BUTTON_FLAGS == 0 {
            return;
        }
        for event in parse_mouse_buttons(button_flags) {
            if let Some(role) = self.feed_synced(event, now_ms, read_sides) {
                fired(role);
            }
        }
    }

    /// Feeds one key transition at the time `now_ms` (any clock in ms; only differences
    /// count). Returns the key whose press it is, the edge of the push-to-talk key, or `None`.
    pub fn feed(&mut self, event: RawKeyEvent, now_ms: u64) -> Option<KeyRole> {
        let on_key = |keys: &HotkeyKeys, vk: u16| {
            keys.presses()
                .map(|chord| chord.filter(|chord| chord.vk == vk))
        };
        match event {
            RawKeyEvent::Down {
                vk, make_code, e0, ..
            } => {
                if let Some(bit) = side_bit(vk, make_code, e0) {
                    self.sides |= bit;
                    self.side_downs[bit.trailing_zeros() as usize] = now_ms;
                    return None;
                }
                let mods = self.mods();
                if let Some(talk) = self.keys.talk_key().filter(|chord| chord.vk == vk) {
                    if self.talk_down {
                        // Auto-repeat of the held key: it is still down.
                        self.talk_fresh = true;
                        return None;
                    }
                    if talk.mods != 0 && talk.mods != mods {
                        return None;
                    }
                    self.talk_down = true;
                    return Some(KeyRole::TalkDown);
                }
                let chords = on_key(&self.keys, vk);
                // A held key: only its first key-down is a press.
                let mut new = [false; 3];
                for (i, chord) in chords.iter().enumerate() {
                    if chord.is_some() {
                        new[i] = !std::mem::replace(&mut self.held[i], true);
                    }
                }
                let pick = |want: u8| {
                    (0..PRESS_ROLES.len())
                        .find(|&i| new[i] && chords[i].is_some_and(|chord| chord.mods == want))
                        .map(|i| PRESS_ROLES[i])
                };
                // A chord with exactly these modifiers, else a key without modifiers while no
                // key on this main key has exactly these modifiers.
                pick(mods).or_else(|| {
                    let exact = chords.iter().flatten().any(|chord| chord.mods == mods);
                    if exact { None } else { pick(0) }
                })
            }
            RawKeyEvent::Up {
                vk, make_code, e0, ..
            } => {
                if let Some(bit) = side_bit(vk, make_code, e0) {
                    self.sides &= !bit;
                    return None;
                }
                for (held, chord) in self.held.iter_mut().zip(on_key(&self.keys, vk)) {
                    if chord.is_some() {
                        *held = false;
                    }
                }
                if self.talk_down && self.keys.talk_key().is_some_and(|chord| chord.vk == vk) {
                    self.talk_down = false;
                    self.talk_fresh = false;
                    return Some(KeyRole::TalkUp);
                }
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use fn8_types::config::{MOD_ALL, VK_F8};

    use super::*;

    const VK_F9: u16 = 0x78;
    const VK_CONTROL: u16 = 0x11;
    const VK_SHIFT: u16 = 0x10;
    const VK_MENU: u16 = 0x12;

    fn down(vk: u16) -> RawKeyEvent {
        RawKeyEvent::Down {
            vk,
            make_code: 0x42,
            e0: false,
            e1: false,
        }
    }

    fn up(vk: u16) -> RawKeyEvent {
        RawKeyEvent::Up {
            vk,
            make_code: 0x42,
            e0: false,
            e1: false,
        }
    }

    fn side(vk: u16, make_code: u16, e0: bool, is_down: bool) -> RawKeyEvent {
        if is_down {
            RawKeyEvent::Down {
                vk,
                make_code,
                e0,
                e1: false,
            }
        } else {
            RawKeyEvent::Up {
                vk,
                make_code,
                e0,
                e1: false,
            }
        }
    }

    fn keys(save: KeyChord, long: Option<KeyChord>) -> ChordMatcher {
        ChordMatcher::new(HotkeyKeys {
            save,
            long,
            talk: None,
            bookmark: None,
        })
    }

    #[test]
    fn plain_f8_fires_once_and_ignores_auto_repeat_and_other_keys() {
        let mut m = keys(KeyChord::new(VK_F8, 0), None);
        assert_eq!(m.feed(down(0x41), 0), None);
        assert_eq!(m.feed(up(0x41), 0), None);
        assert_eq!(m.feed(down(VK_F8), 0), Some(KeyRole::Save));
        // Auto-repeat while held does not fire, also around another key.
        assert_eq!(m.feed(down(VK_F8), 0), None);
        assert_eq!(m.feed(down(0x41), 0), None);
        assert_eq!(m.feed(up(0x41), 0), None);
        assert_eq!(m.feed(down(VK_F8), 0), None);
        assert_eq!(m.feed(up(VK_F8), 0), None);
        assert_eq!(m.feed(down(VK_F8), 0), Some(KeyRole::Save));
    }

    #[test]
    fn plain_key_still_fires_while_a_game_modifier_is_held() {
        // F8 alone as before: Shift held to run in a game does not block the save.
        let mut m = keys(KeyChord::new(VK_F8, 0), None);
        assert_eq!(m.feed(down(VK_SHIFT), 0), None);
        assert_eq!(m.mods(), MOD_SHIFT);
        assert_eq!(m.feed(down(VK_F8), 0), Some(KeyRole::Save));
    }

    #[test]
    fn chord_needs_exactly_its_modifiers() {
        let mut m = keys(KeyChord::new(VK_F8, MOD_CTRL), None);
        // No modifier: no press.
        assert_eq!(m.feed(down(VK_F8), 0), None);
        assert_eq!(m.feed(up(VK_F8), 0), None);
        // The wrong modifier: no press.
        assert_eq!(m.feed(down(VK_MENU), 0), None);
        assert_eq!(m.feed(down(VK_F8), 0), None);
        assert_eq!(m.feed(up(VK_F8), 0), None);
        // Ctrl and Alt: one modifier too many.
        assert_eq!(m.feed(down(VK_CONTROL), 0), None);
        assert_eq!(m.feed(down(VK_F8), 0), None);
        assert_eq!(m.feed(up(VK_F8), 0), None);
        assert_eq!(m.feed(up(VK_MENU), 0), None);
        // Ctrl alone: the press.
        assert_eq!(m.feed(down(VK_F8), 0), Some(KeyRole::Save));
        assert_eq!(m.feed(down(VK_F8), 0), None, "auto-repeat");
        assert_eq!(m.feed(up(VK_F8), 0), None);
        // Ctrl up: F8 alone does nothing again.
        assert_eq!(m.feed(up(VK_CONTROL), 0), None);
        assert_eq!(m.mods(), 0);
        assert_eq!(m.feed(down(VK_F8), 0), None);
    }

    #[test]
    fn modifier_counts_while_either_side_is_down() {
        let mut m = keys(KeyChord::new(VK_F8, MOD_CTRL | MOD_SHIFT), None);
        // Left Ctrl, Right Ctrl (E0), Left Shift, Right Shift (scan code 0x36).
        assert_eq!(m.feed(side(VK_CONTROL, 0x1D, false, true), 0), None);
        assert_eq!(m.feed(side(VK_CONTROL, 0x1D, true, true), 0), None);
        assert_eq!(m.feed(side(VK_SHIFT, 0x36, false, true), 0), None);
        // Left Ctrl up: Right Ctrl still holds Ctrl.
        assert_eq!(m.feed(side(VK_CONTROL, 0x1D, false, false), 0), None);
        assert_eq!(m.mods(), MOD_CTRL | MOD_SHIFT);
        assert_eq!(m.feed(down(VK_F8), 0), Some(KeyRole::Save));
        assert_eq!(m.feed(up(VK_F8), 0), None);
        assert_eq!(m.feed(side(VK_SHIFT, 0x36, false, false), 0), None);
        assert_eq!(m.mods(), MOD_CTRL);
        assert_eq!(m.feed(down(VK_F8), 0), None);
        // The side codes and the Windows keys.
        let mut all = keys(KeyChord::new(0x41, MOD_ALL), None);
        for vk in [0xA3, 0xA4, 0xA1, 0x5C] {
            assert_eq!(all.feed(down(vk), 0), None);
        }
        assert_eq!(all.mods(), MOD_ALL);
        assert_eq!(all.feed(down(0x41), 0), Some(KeyRole::Save));
    }

    #[test]
    fn save_and_long_on_one_key_split_by_modifiers() {
        let mut m = keys(
            KeyChord::new(VK_F8, 0),
            Some(KeyChord::new(VK_F8, MOD_CTRL)),
        );
        assert_eq!(m.feed(down(VK_F8), 0), Some(KeyRole::Save));
        assert_eq!(m.feed(up(VK_F8), 0), None);
        assert_eq!(m.feed(down(VK_CONTROL), 0), None);
        assert_eq!(m.feed(down(VK_F8), 0), Some(KeyRole::Long));
        assert_eq!(m.feed(down(VK_F8), 0), None, "auto-repeat");
        assert_eq!(m.feed(up(VK_F8), 0), None);
        assert_eq!(m.feed(up(VK_CONTROL), 0), None);
        // Shift: no exact match, so the key without modifiers takes it.
        assert_eq!(m.feed(down(VK_SHIFT), 0), None);
        assert_eq!(m.feed(down(VK_F8), 0), Some(KeyRole::Save));
    }

    #[test]
    fn long_key_without_modifiers_on_its_own_key() {
        let mut m = keys(KeyChord::new(VK_F8, 0), Some(KeyChord::new(VK_F9, 0)));
        assert_eq!(m.feed(down(VK_F9), 0), Some(KeyRole::Long));
        assert_eq!(m.feed(down(VK_F8), 0), Some(KeyRole::Save));
        assert_eq!(m.feed(down(VK_F9), 0), None, "auto-repeat");
        assert_eq!(m.feed(up(VK_F9), 0), None);
        assert_eq!(m.feed(down(VK_SHIFT), 0), None);
        assert_eq!(m.feed(down(VK_F9), 0), Some(KeyRole::Long));
    }

    #[test]
    fn mouse_side_buttons_map_to_xbutton_keys() {
        let events: Vec<RawKeyEvent> = parse_mouse_buttons(RI_MOUSE_BUTTON_4_DOWN).collect();
        assert_eq!(events, [down_code(VK_XBUTTON1)]);
        let both: Vec<RawKeyEvent> =
            parse_mouse_buttons(RI_MOUSE_BUTTON_4_UP | RI_MOUSE_BUTTON_5_DOWN).collect();
        assert_eq!(both, [up_code(VK_XBUTTON1), down_code(VK_XBUTTON2)]);
        // A move (no flag), the left button (0x0001) and the wheel (0x0400) give nothing.
        assert_eq!(parse_mouse_buttons(0).count(), 0);
        assert_eq!(parse_mouse_buttons(0x0001 | 0x0400).count(), 0);

        let mut m = keys(KeyChord::new(VK_F8, 0), Some(KeyChord::new(VK_XBUTTON2, 0)));
        assert!(m.keys().uses_mouse());
        let mut fired = Vec::new();
        for flags in [
            RI_MOUSE_BUTTON_5_DOWN,
            RI_MOUSE_BUTTON_5_UP,
            RI_MOUSE_BUTTON_4_DOWN,
        ] {
            fired.extend(parse_mouse_buttons(flags).filter_map(|e| m.feed(e, 0)));
        }
        assert_eq!(fired, [KeyRole::Long]);
        // Shift+Mouse 4 as the save key.
        let mut shift = keys(KeyChord::new(VK_XBUTTON1, MOD_SHIFT), None);
        assert_eq!(shift.feed(down(VK_SHIFT), 0), None);
        let fired: Vec<KeyRole> = parse_mouse_buttons(RI_MOUSE_BUTTON_4_DOWN)
            .filter_map(|e| shift.feed(e, 0))
            .collect();
        assert_eq!(fired, [KeyRole::Save]);
        assert!(
            !HotkeyKeys {
                save: KeyChord::new(VK_F8, MOD_CTRL),
                long: None,
                talk: None,
                bookmark: None,
            }
            .uses_mouse()
        );
    }

    fn down_code(vk: u16) -> RawKeyEvent {
        RawKeyEvent::Down {
            vk,
            make_code: 0,
            e0: false,
            e1: false,
        }
    }

    fn up_code(vk: u16) -> RawKeyEvent {
        RawKeyEvent::Up {
            vk,
            make_code: 0,
            e0: false,
            e1: false,
        }
    }

    /// The roles that one `RAWMOUSE` record fires, in order ([`ChordMatcher::feed_mouse`]).
    fn mouse_roles(
        m: &mut ChordMatcher,
        flags: u16,
        now_ms: u64,
        read_sides: &mut impl FnMut() -> u8,
    ) -> Vec<KeyRole> {
        let mut roles = Vec::new();
        m.feed_mouse(flags, now_ms, read_sides, &mut |role| roles.push(role));
        roles
    }

    #[test]
    fn new_keys_clear_the_held_state_of_a_changed_key() {
        let mut m = keys(KeyChord::new(VK_F8, 0), None);
        assert_eq!(m.feed(down(VK_F8), 0), Some(KeyRole::Save));
        let _ = m.set_keys(HotkeyKeys {
            save: KeyChord::new(VK_F9, 0),
            long: None,
            talk: None,
            bookmark: None,
        });
        assert_eq!(m.feed(down(VK_F9), 0), Some(KeyRole::Save));
        assert_eq!(m.feed(down(VK_F8), 0), None);
    }

    /// A lost key-up of a modifier (Win+L, Ctrl+Alt+Del, a UAC prompt) does not block a chord:
    /// the press of a watched main key reads the true modifiers first, and drops a modifier
    /// whose key-down is 1 s old or older.
    #[test]
    fn a_lost_modifier_key_up_is_cleared_at_the_next_press() {
        let mut m = keys(
            KeyChord::new(VK_F8, MOD_CTRL),
            Some(KeyChord::new(VK_F8, 0)),
        );
        // Alt goes down at 0 ms; its key-up never comes.
        assert_eq!(m.feed(down(VK_MENU), 0), None);
        assert_eq!(m.mods(), MOD_ALT);
        // 5 s later: the key state says nothing is down, so Alt goes. Ctrl and F8 save.
        m.sync_sides(0, 5_000);
        assert_eq!(m.mods(), 0);
        assert_eq!(m.feed(down(VK_CONTROL), 5_000), None);
        assert_eq!(m.feed(down(VK_F8), 5_000), Some(KeyRole::Save));
        assert_eq!(m.feed(up(VK_F8), 5_000), None);
        // Through `feed_synced`: Alt (lost again) goes, Ctrl (left) is still down.
        assert_eq!(m.feed(down(VK_MENU), 5_100), None);
        let mut reads = 0;
        let mut read = || {
            reads += 1;
            1 // Left Ctrl.
        };
        assert_eq!(
            m.feed_synced(down(VK_F8), 9_000, &mut read),
            Some(KeyRole::Save)
        );
        assert_eq!(m.mods(), MOD_CTRL);
        // Other keys and key-ups read nothing.
        assert_eq!(m.feed_synced(up(VK_F8), 9_000, &mut read), None);
        assert_eq!(m.feed_synced(down(0x41), 9_000, &mut read), None);
        assert_eq!(reads, 1);
        // Ctrl up was lost too: plain F8 is the long key again, not blocked by Ctrl.
        assert_eq!(
            m.feed_synced(down(VK_F8), 12_000, &mut || 0),
            Some(KeyRole::Long)
        );
        // A side button reads the modifiers too.
        let mut mouse = keys(KeyChord::new(VK_XBUTTON1, MOD_SHIFT), None);
        assert_eq!(mouse.feed(down(VK_CONTROL), 0), None);
        assert_eq!(
            mouse_roles(&mut mouse, RI_MOUSE_BUTTON_4_DOWN, 2_000, &mut || 0b1_0000),
            [KeyRole::Save]
        );
        // The bit order of `sync_sides` is the order of `SIDE_VKS`.
        for (i, &vk) in SIDE_VKS.iter().enumerate() {
            assert_eq!(side_bit(vk, 0, false), Some(1 << i), "{vk:#x}");
        }
    }

    /// An instant chord (a macro: Ctrl down, F8 down, F8 up, Ctrl up, all before the
    /// listener reads the key state) still saves: the read says nothing is down, but the
    /// key-down of Ctrl is fresh.
    #[test]
    fn an_instant_chord_saves_although_the_key_state_reads_it_as_over() {
        for long in [None, Some(KeyChord::new(VK_F8, 0))] {
            let mut m = keys(KeyChord::new(VK_F8, MOD_CTRL), long);
            let mut fired = Vec::new();
            for event in [down(VK_CONTROL), down(VK_F8), up(VK_F8), up(VK_CONTROL)] {
                fired.extend(m.feed_synced(event, 100, &mut || 0));
            }
            assert_eq!(fired, [KeyRole::Save], "long key {long:?}");
            assert_eq!(m.mods(), 0);
        }
    }

    fn talk(save: KeyChord, long: Option<KeyChord>, talk: KeyChord) -> ChordMatcher {
        ChordMatcher::new(HotkeyKeys {
            save,
            long,
            talk: Some(talk),
            bookmark: None,
        })
    }

    /// Push-to-talk is a hold: one `TalkDown` at the key-down (auto-repeat gives nothing),
    /// one `TalkUp` at the key-up. A key without modifiers also opens while a game modifier
    /// is held; a key with modifiers needs exactly them, and the release of a modifier while
    /// held does not close it. The save key still saves meanwhile.
    #[test]
    fn push_to_talk_reports_the_key_down_and_the_key_up() {
        const VK_V: u16 = 0x56;
        let mut m = talk(KeyChord::new(VK_F8, 0), None, KeyChord::new(VK_V, 0));
        assert_eq!(m.feed(down(VK_V), 0), Some(KeyRole::TalkDown));
        assert!(m.talk_held());
        for _ in 0..3 {
            assert_eq!(m.feed(down(VK_V), 0), None, "auto-repeat");
        }
        assert_eq!(m.feed(down(VK_F8), 0), Some(KeyRole::Save));
        assert_eq!(m.feed(up(VK_F8), 0), None);
        assert_eq!(m.feed(up(VK_V), 0), Some(KeyRole::TalkUp));
        assert!(!m.talk_held());
        assert_eq!(m.feed(up(VK_V), 0), None, "a second key-up");
        // Shift held to run: the plain key still opens.
        assert_eq!(m.feed(down(VK_SHIFT), 0), None);
        assert_eq!(m.feed(down(VK_V), 0), Some(KeyRole::TalkDown));
        assert_eq!(m.feed(up(VK_V), 0), Some(KeyRole::TalkUp));

        // Ctrl+V: needs Ctrl alone; Ctrl up while held does not close.
        let mut ctrl = talk(KeyChord::new(VK_F8, 0), None, KeyChord::new(VK_V, MOD_CTRL));
        assert_eq!(ctrl.feed(down(VK_V), 0), None);
        assert_eq!(ctrl.feed(up(VK_V), 0), None);
        assert_eq!(ctrl.feed(down(VK_CONTROL), 0), None);
        assert_eq!(ctrl.feed(down(VK_V), 0), Some(KeyRole::TalkDown));
        assert_eq!(ctrl.feed(up(VK_CONTROL), 0), None);
        assert!(ctrl.talk_held());
        assert_eq!(ctrl.feed(up(VK_V), 0), Some(KeyRole::TalkUp));

        // A mouse side button reads the mouse and reports both edges.
        let mut mouse = talk(KeyChord::new(VK_F8, 0), None, KeyChord::new(VK_XBUTTON2, 0));
        assert!(mouse.keys().uses_mouse());
        assert_eq!(
            mouse_roles(&mut mouse, RI_MOUSE_BUTTON_5_DOWN, 0, &mut || 0),
            [KeyRole::TalkDown]
        );
        assert_eq!(
            mouse_roles(&mut mouse, RI_MOUSE_BUTTON_5_UP, 0, &mut || 0),
            [KeyRole::TalkUp]
        );
    }

    /// One mouse report with 2 side-button changes of 2 keys of fn8 gives both roles: the
    /// release of the push-to-talk button is never lost behind a save on the other button.
    #[test]
    fn one_mouse_record_reports_every_role() {
        // Push to talk on Mouse 4, the save key on Mouse 5.
        let mut m = talk(
            KeyChord::new(VK_XBUTTON2, 0),
            None,
            KeyChord::new(VK_XBUTTON1, 0),
        );
        assert_eq!(
            mouse_roles(&mut m, RI_MOUSE_BUTTON_4_DOWN, 0, &mut || 0),
            [KeyRole::TalkDown]
        );
        assert_eq!(
            mouse_roles(
                &mut m,
                RI_MOUSE_BUTTON_4_UP | RI_MOUSE_BUTTON_5_DOWN,
                0,
                &mut || 0
            ),
            [KeyRole::TalkUp, KeyRole::Save]
        );
        assert!(!m.talk_held());
        // The reverse: Mouse 5 (the save key) up and Mouse 4 (push to talk) down.
        assert_eq!(
            mouse_roles(
                &mut m,
                RI_MOUSE_BUTTON_4_DOWN | RI_MOUSE_BUTTON_5_UP,
                0,
                &mut || 0
            ),
            [KeyRole::TalkDown]
        );
        assert!(m.talk_held());
        // Push to talk on Mouse 5, the long key on Mouse 4: Mouse 4 down and Mouse 5 up.
        let mut long = talk(
            KeyChord::new(VK_F8, 0),
            Some(KeyChord::new(VK_XBUTTON1, 0)),
            KeyChord::new(VK_XBUTTON2, 0),
        );
        assert_eq!(
            mouse_roles(&mut long, RI_MOUSE_BUTTON_5_DOWN, 0, &mut || 0),
            [KeyRole::TalkDown]
        );
        assert_eq!(
            mouse_roles(
                &mut long,
                RI_MOUSE_BUTTON_4_DOWN | RI_MOUSE_BUTTON_5_UP,
                0,
                &mut || 0
            ),
            [KeyRole::Long, KeyRole::TalkUp]
        );
        assert!(!long.talk_held());
    }

    /// The clash rule of the matcher: a push-to-talk key on the main key of the save key or
    /// of the long key is ignored, so one key-down never both saves and opens the microphone.
    #[test]
    fn push_to_talk_on_the_main_key_of_another_key_is_ignored() {
        let same_save = talk(
            KeyChord::new(VK_F8, 0),
            None,
            KeyChord::new(VK_F8, MOD_CTRL),
        );
        assert_eq!(same_save.keys().talk_key(), None);
        let mut same_long = talk(
            KeyChord::new(VK_F8, 0),
            Some(KeyChord::new(VK_F9, MOD_SHIFT)),
            KeyChord::new(VK_F9, 0),
        );
        assert_eq!(same_long.keys().talk_key(), None);
        assert_eq!(same_long.feed(down(VK_F9), 0), None);
        assert_eq!(same_long.feed(up(VK_F9), 0), None);
        assert_eq!(same_long.feed(down(VK_SHIFT), 0), None);
        assert_eq!(same_long.feed(down(VK_F9), 0), Some(KeyRole::Long));
        // A mouse push-to-talk key on the save button does not read the mouse for it.
        let mouse = talk(
            KeyChord::new(VK_F8, 0),
            Some(KeyChord::new(VK_XBUTTON1, 0)),
            KeyChord::new(VK_XBUTTON1, MOD_CTRL),
        );
        assert_eq!(mouse.keys().talk_key(), None);
        let free = talk(KeyChord::new(VK_F8, 0), None, KeyChord::new(VK_F9, 0));
        assert_eq!(free.keys().talk_key(), Some(KeyChord::new(VK_F9, 0)));
    }

    /// The stuck-key guard: a key-up that never arrives (focus to a secure desktop) closes at
    /// the first 1 s check without an auto-repeat since the last check while the key state
    /// reads up. A held key (auto-repeat, or the key state down) stays open. A new
    /// push-to-talk key ends a held one with `TalkUp`.
    #[test]
    fn a_lost_push_to_talk_key_up_closes_at_the_next_check() {
        const VK_V: u16 = 0x56;
        let mut m = talk(KeyChord::new(VK_F8, 0), None, KeyChord::new(VK_V, 0));
        assert_eq!(m.check_talk(false), None, "nothing held");
        assert_eq!(m.feed(down(VK_V), 0), Some(KeyRole::TalkDown));
        // The first check after the press: the key-up was lost, the key state says up.
        assert_eq!(m.check_talk(false), Some(KeyRole::TalkUp));
        assert!(!m.talk_held());
        assert_eq!(m.check_talk(false), None);
        // The late key-up gives nothing; the next press opens again.
        assert_eq!(m.feed(up(VK_V), 0), None);
        assert_eq!(m.feed(down(VK_V), 0), Some(KeyRole::TalkDown));
        // Held keyboard key: auto-repeat came since the last check.
        assert_eq!(m.feed(down(VK_V), 0), None);
        assert_eq!(m.check_talk(false), None);
        // Held mouse button (no repeat): the key state says down.
        assert_eq!(m.check_talk(true), None);
        assert!(m.talk_held());
        // The key-up was lost: no auto-repeat since the last check, the key state says up.
        assert_eq!(m.check_talk(false), Some(KeyRole::TalkUp));
        // A new push-to-talk key ends the held key with `TalkUp`; the same key keeps it.
        assert_eq!(m.feed(down(VK_V), 0), Some(KeyRole::TalkDown));
        let same = m.keys();
        assert_eq!(m.set_keys(same), None);
        assert!(m.talk_held());
        assert_eq!(
            m.set_keys(HotkeyKeys {
                save: KeyChord::new(VK_F8, 0),
                long: None,
                talk: Some(KeyChord::new(VK_F9, 0)),
                bookmark: None,
            }),
            Some(KeyRole::TalkUp)
        );
        assert!(!m.talk_held());
        assert_eq!(m.feed(up(VK_V), 0), None);
        assert_eq!(
            m.set_keys(HotkeyKeys {
                save: KeyChord::new(VK_F8, 0),
                long: None,
                talk: None,
                bookmark: None,
            }),
            None,
            "no key held"
        );
        // The press of the push-to-talk key reads the true modifiers first (WP-MD1 sync): a
        // lost Ctrl key-up does not block a key that needs no Ctrl.
        let mut ctrl = talk(
            KeyChord::new(VK_F8, 0),
            None,
            KeyChord::new(VK_V, MOD_SHIFT),
        );
        assert_eq!(ctrl.feed(down(VK_CONTROL), 0), None);
        let mut reads = 0;
        assert_eq!(
            ctrl.feed_synced(down(VK_V), 5_000, &mut || {
                reads += 1;
                0b1_0000 // Left Shift.
            }),
            Some(KeyRole::TalkDown)
        );
        // Auto-repeat of the held key reads nothing.
        assert_eq!(ctrl.feed_synced(down(VK_V), 5_030, &mut || 0), None);
        assert_eq!(reads, 1);
    }

    fn three(save: KeyChord, long: Option<KeyChord>, bookmark: KeyChord) -> ChordMatcher {
        ChordMatcher::new(HotkeyKeys {
            save,
            long,
            talk: None,
            bookmark: Some(bookmark),
        })
    }

    /// The mark key (WP-MD6) on its own key, and on the main key of the save key and the
    /// long key, split by the modifiers: each press goes to exactly one key.
    #[test]
    fn mark_key_fires_once_and_splits_a_shared_key_by_modifiers() {
        let mut own = three(KeyChord::new(VK_F8, 0), None, KeyChord::new(VK_F9, 0));
        assert_eq!(own.feed(down(VK_F9), 0), Some(KeyRole::Bookmark));
        assert_eq!(own.feed(down(VK_F9), 0), None, "auto-repeat");
        assert_eq!(own.feed(down(VK_F8), 0), Some(KeyRole::Save));
        assert_eq!(own.feed(up(VK_F9), 0), None);
        // A game modifier does not block a mark key without modifiers.
        assert_eq!(own.feed(down(VK_SHIFT), 0), None);
        assert_eq!(own.feed(down(VK_F9), 0), Some(KeyRole::Bookmark));

        let mut shared = three(
            KeyChord::new(VK_F8, 0),
            Some(KeyChord::new(VK_F8, MOD_CTRL)),
            KeyChord::new(VK_F8, MOD_SHIFT),
        );
        let press = |m: &mut ChordMatcher, mods: &[u16]| {
            for &vk in mods {
                m.feed(down(vk), 0);
            }
            let fired = m.feed(down(VK_F8), 0);
            m.feed(up(VK_F8), 0);
            for &vk in mods {
                m.feed(up(vk), 0);
            }
            fired
        };
        assert_eq!(press(&mut shared, &[]), Some(KeyRole::Save));
        assert_eq!(press(&mut shared, &[VK_CONTROL]), Some(KeyRole::Long));
        assert_eq!(press(&mut shared, &[VK_SHIFT]), Some(KeyRole::Bookmark));
        // Alt matches no key exactly: the key without modifiers (the save key) takes it.
        assert_eq!(press(&mut shared, &[VK_MENU]), Some(KeyRole::Save));
        // A mouse side button as the mark key turns the mouse on.
        let mouse = HotkeyKeys {
            save: KeyChord::new(VK_F8, 0),
            long: None,
            talk: None,
            bookmark: Some(KeyChord::new(VK_XBUTTON2, 0)),
        };
        assert!(mouse.uses_mouse());
        let mut m = ChordMatcher::new(mouse);
        assert_eq!(
            mouse_roles(&mut m, RI_MOUSE_BUTTON_5_DOWN, 0, &mut || 0),
            [KeyRole::Bookmark]
        );
        // A new mark key clears the held state of the old one only.
        assert_eq!(m.feed(down(VK_F8), 0), Some(KeyRole::Save));
        let _ = m.set_keys(HotkeyKeys {
            bookmark: Some(KeyChord::new(VK_XBUTTON1, 0)),
            ..mouse
        });
        assert_eq!(m.feed(down(VK_F8), 0), None, "the save key is still held");
        assert_eq!(
            mouse_roles(&mut m, RI_MOUSE_BUTTON_4_DOWN, 0, &mut || 0),
            [KeyRole::Bookmark]
        );
    }

    /// The 4 keys of fn8 at once (WP-MD5 with WP-MD6): one mouse report with 2 changes gives
    /// the mark and the end of push-to-talk; a push-to-talk key on the main key of the mark
    /// key is ignored; a modifier key alone is never the push-to-talk key or the mark key.
    #[test]
    fn push_to_talk_and_the_mark_key_work_together() {
        let keys = HotkeyKeys {
            save: KeyChord::new(VK_F8, 0),
            long: Some(KeyChord::new(VK_F9, 0)),
            talk: Some(KeyChord::new(VK_XBUTTON1, 0)),
            bookmark: Some(KeyChord::new(VK_XBUTTON2, 0)),
        };
        let mut m = ChordMatcher::new(keys);
        assert_eq!(
            mouse_roles(&mut m, RI_MOUSE_BUTTON_4_DOWN, 0, &mut || 0),
            [KeyRole::TalkDown]
        );
        assert_eq!(
            mouse_roles(
                &mut m,
                RI_MOUSE_BUTTON_4_UP | RI_MOUSE_BUTTON_5_DOWN,
                0,
                &mut || 0
            ),
            [KeyRole::TalkUp, KeyRole::Bookmark]
        );
        assert_eq!(m.feed(down(VK_F9), 0), Some(KeyRole::Long));
        // Push to talk on the mark button: ignored, the mark key works.
        let same = HotkeyKeys {
            talk: Some(KeyChord::new(VK_XBUTTON2, MOD_CTRL)),
            ..keys
        };
        assert_eq!(same.talk_key(), None);
        // Shift, Ctrl, Alt and the Windows keys alone are refused for both.
        for vk in [VK_SHIFT, VK_CONTROL, VK_MENU, 0xA0, 0xA3, 0x5B] {
            let modifier = HotkeyKeys {
                talk: Some(KeyChord::new(vk, 0)),
                bookmark: Some(KeyChord::new(vk, 0)),
                ..keys
            };
            assert_eq!(modifier.talk_key(), None, "{vk:#x}");
            assert_eq!(modifier.bookmark_key(), None, "{vk:#x}");
        }
    }

    /// A key-up of the push-to-talk key clears its auto-repeat mark: a later press whose
    /// key-up is lost closes at the first check, not one check later.
    #[test]
    fn a_key_up_clears_the_auto_repeat_of_push_to_talk() {
        const VK_V: u16 = 0x56;
        let mut m = talk(KeyChord::new(VK_F8, 0), None, KeyChord::new(VK_V, 0));
        assert_eq!(m.feed(down(VK_V), 0), Some(KeyRole::TalkDown));
        assert_eq!(m.feed(down(VK_V), 0), None, "auto-repeat");
        assert_eq!(m.feed(up(VK_V), 0), Some(KeyRole::TalkUp));
        assert_eq!(m.feed(down(VK_V), 0), Some(KeyRole::TalkDown));
        assert_eq!(m.check_talk(false), Some(KeyRole::TalkUp));
    }

    #[test]
    fn packed_keys_round_trip() {
        for set in [
            HotkeyKeys {
                save: KeyChord::new(VK_F8, 0),
                long: None,
                talk: None,
                bookmark: None,
            },
            HotkeyKeys {
                save: KeyChord::new(VK_XBUTTON1, MOD_ALL),
                long: Some(KeyChord::new(0x5A, MOD_CTRL | MOD_WIN)),
                talk: Some(KeyChord::new(0xFE, MOD_ALL)),
                bookmark: None,
            },
            HotkeyKeys {
                save: KeyChord::new(VK_F8, MOD_SHIFT),
                long: None,
                talk: Some(KeyChord::new(VK_XBUTTON2, 0)),
                bookmark: None,
            },
            HotkeyKeys {
                save: KeyChord::new(0xFE, MOD_ALL),
                long: Some(KeyChord::new(0x13, MOD_ALT)),
                talk: Some(KeyChord::new(0x56, MOD_SHIFT)),
                bookmark: Some(KeyChord::new(VK_XBUTTON1, MOD_CTRL | MOD_WIN)),
            },
        ] {
            assert_eq!(HotkeyKeys::unpack(set.pack()), set);
        }
        // 4 chords of 12 bits: 48 bits. A code above 255 is no Windows key: no key.
        let wide = HotkeyKeys {
            save: KeyChord::new(0xFE, MOD_ALL),
            long: Some(KeyChord::new(0xFE, MOD_ALL)),
            talk: Some(KeyChord::new(0xFE, MOD_ALL)),
            bookmark: Some(KeyChord::new(0x100, MOD_ALL)),
        };
        assert!(wide.pack() < 1 << 48);
        assert_eq!(HotkeyKeys::unpack(wide.pack()).bookmark, None);
    }

    /// The CPU limit of the mouse path: with a side button bound, each mouse record reaches
    /// the listener. 10 s of an 8000 Hz mouse (80,000 move records, 1 click) go through
    /// [`ChordMatcher::feed_mouse`] in less than 20 ms (a debug build): under 0.2% of one
    /// core. The Win32 part (`GetRawInputData`, one call for each record) is not in this
    /// number.
    #[test]
    fn mouse_records_of_an_8_khz_mouse_cost_under_the_limit() {
        const RECORDS: usize = 80_000;
        const LIMIT: Duration = Duration::from_millis(20);
        let mut m = keys(KeyChord::new(VK_F8, 0), Some(KeyChord::new(VK_XBUTTON1, 0)));
        let mut best = Duration::MAX;
        let mut fired = 0usize;
        for _ in 0..5 {
            let start = Instant::now();
            for i in 0..RECORDS {
                let flags = match i {
                    1000 => RI_MOUSE_BUTTON_4_DOWN,
                    1001 => RI_MOUSE_BUTTON_4_UP,
                    _ => std::hint::black_box(0),
                };
                m.feed_mouse(flags, 0, &mut || 0, &mut |_| fired += 1);
            }
            best = best.min(start.elapsed());
        }
        assert_eq!(fired, 5);
        println!("{RECORDS} mouse records: {best:?}");
        assert!(
            best < LIMIT,
            "{RECORDS} mouse records took {best:?}, limit {LIMIT:?}"
        );
    }
}
