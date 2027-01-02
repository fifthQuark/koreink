// SPDX-License-Identifier: MIT OR Apache-2.0
//! On-screen keyboard keys through the input method (docs/15, M3 carry-over in `docs/plans/m4.md`).
//!
//! Smithay 0.7.1 sends `zwp_virtual_keyboard_v1` keys straight to the focused app and never through
//! the keyboard grab an input method takes with `zwp_input_method_v2.grab_keyboard`. So with fcitx5
//! running, squeekboard's keys reached the app as plain letters, past fcitx5.
//!
//! Kore Ink keeps Smithay's handlers and puts a thin layer in front of two of them:
//!
//! - `zwp_input_method_v2`: notes which client took the keyboard grab, then hands over to Smithay.
//! - `zwp_virtual_keyboard_v1`: keeps its own copy of each virtual keyboard's keymap and modifiers.
//!   While an input method holds the grab, a key from any *other* client's virtual keyboard is
//!   turned into the symbol it means, then into the seat key (and Shift) that gives that symbol,
//!   and typed on the seat keyboard. The seat keyboard sends it to the grab, as for a hardware key.
//!   The input method's own virtual keyboard (fcitx5 handing back keys it does not use) always goes
//!   straight to the app, as before, or the keys would loop.
//!
//! A key goes straight to the app, as before, when no input method holds the grab, when its symbol
//! is not on the seat keymap (a Hebrew layout on a Latin seat keymap, for example), or when the
//! virtual keyboard holds Control, Alt or Super (shortcuts are not for the input method).

use std::collections::HashMap;
use std::fmt;
use std::fs::File;
use std::os::fd::OwnedFd;
use std::os::unix::fs::FileExt;

use smithay::backend::input::KeyState;
use smithay::input::keyboard::{FilterResult, Keycode, Keysym, keysyms, xkb};
use smithay::reexports::wayland_protocols_misc::zwp_input_method_v2::server::zwp_input_method_v2::{
    self, ZwpInputMethodV2,
};
use smithay::reexports::wayland_protocols_misc::zwp_virtual_keyboard_v1::server::zwp_virtual_keyboard_v1::{
    self, ZwpVirtualKeyboardV1,
};
use smithay::reexports::wayland_server::backend::{ClientId, ObjectId};
use smithay::reexports::wayland_server::protocol::wl_keyboard::KeymapFormat;
use smithay::reexports::wayland_server::{Client, DataInit, Dispatch, DisplayHandle, Resource};
use smithay::utils::SERIAL_COUNTER;
use smithay::wayland::input_method::{
    InputMethodManagerState, InputMethodSeat, InputMethodUserData,
};
use smithay::wayland::virtual_keyboard::{VirtualKeyboardManagerState, VirtualKeyboardUserData};

use crate::state::Koreink;

/// Largest virtual keyboard keymap read. Squeekboard's are a few KiB.
const MAX_KEYMAP: usize = 1 << 20;
/// xkb key codes are Linux key codes plus 8.
const XKB_OFFSET: u32 = 8;

/// One virtual keyboard's keymap and modifiers, as Kore Ink's own copy.
struct Board {
    state: xkb::State,
}

/// Where a pressed on-screen key went, so its release goes the same way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Typed {
    /// The seat key (an xkb key code).
    pub key: Keycode,
    /// The seat's Shift key, held around `key`, when the symbol needs it.
    pub shift: Option<Keycode>,
}

/// Virtual keyboards and the input method that holds the keyboard grab.
#[derive(Default)]
pub struct Typing {
    /// The client that last took the input method keyboard grab.
    grab_owner: Option<ClientId>,
    boards: HashMap<ObjectId, Board>,
    /// On-screen keys pressed now that went through the seat, by virtual keyboard and key.
    pressed: HashMap<(ObjectId, u32), Typed>,
}

impl fmt::Debug for Typing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Typing")
            .field("grab_owner", &self.grab_owner)
            .field("boards", &self.boards.len())
            .field("pressed", &self.pressed)
            .finish()
    }
}

impl Typing {
    /// A virtual keyboard sent a keymap. A keymap that cannot be read leaves the keyboard without
    /// one here, so its keys go straight to the app, as before.
    fn keymap(&mut self, id: ObjectId, format: u32, fd: &OwnedFd, size: u32) {
        self.boards.remove(&id);
        if format != KeymapFormat::XkbV1 as u32 {
            return;
        }
        let Some(text) = read_keymap(fd, size) else {
            return;
        };
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        if let Some(keymap) = xkb::Keymap::new_from_string(
            &context,
            text,
            xkb::KEYMAP_FORMAT_TEXT_V1,
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        ) {
            self.boards.insert(
                id,
                Board {
                    state: xkb::State::new(&keymap),
                },
            );
        }
    }

    fn modifiers(&mut self, id: &ObjectId, depressed: u32, latched: u32, locked: u32, group: u32) {
        if let Some(board) = self.boards.get_mut(id) {
            board
                .state
                .update_mask(depressed, latched, locked, 0, 0, group);
        }
    }

    fn forget(&mut self, id: &ObjectId) {
        self.boards.remove(id);
        self.pressed.retain(|(board, _), _| board != id);
    }

    /// The symbol a virtual keyboard key means now, if it should go to the input method.
    fn symbol(&self, id: &ObjectId, key: u32) -> Option<Keysym> {
        let state = &self.boards.get(id)?.state;
        let effective = xkb::STATE_MODS_EFFECTIVE;
        if [xkb::MOD_NAME_CTRL, xkb::MOD_NAME_ALT, xkb::MOD_NAME_LOGO]
            .iter()
            .any(|m| state.mod_name_is_active(m, effective))
        {
            return None;
        }
        let sym = state.key_get_one_sym(Keycode::new(key.checked_add(XKB_OFFSET)?));
        (sym.raw() != keysyms::KEY_NoSymbol).then_some(sym)
    }
}

/// Read a keymap the client shared. Never reads more than [`MAX_KEYMAP`].
fn read_keymap(fd: &OwnedFd, size: u32) -> Option<String> {
    let size = usize::try_from(size).ok()?;
    if size == 0 || size > MAX_KEYMAP {
        return None;
    }
    let file = File::from(fd.try_clone().ok()?);
    let mut buf = vec![0u8; size];
    file.read_exact_at(&mut buf, 0).ok()?;
    // The text ends at the first NUL, if there is one.
    if let Some(end) = buf.iter().position(|&b| b == 0) {
        buf.truncate(end);
    }
    String::from_utf8(buf).ok()
}

/// The seat key that gives `sym` in `layout`, and whether Shift is needed. A key that gives it on
/// the first level wins over one that needs Shift. Levels past the second (AltGr) are not used.
pub fn seat_key(keymap: &xkb::Keymap, layout: u32, sym: Keysym) -> Option<(Keycode, bool)> {
    let mut shifted = None;
    let (min, max) = (keymap.min_keycode().raw(), keymap.max_keycode().raw());
    for raw in min..=max {
        let key = Keycode::new(raw);
        if keymap.num_layouts_for_key(key) <= layout {
            continue;
        }
        let levels = keymap.num_levels_for_key(key, layout).min(2);
        for level in 0..levels {
            if keymap.key_get_syms_by_level(key, layout, level) == [sym] {
                if level == 0 {
                    return Some((key, false));
                }
                shifted = shifted.or(Some((key, true)));
            }
        }
    }
    shifted
}

impl Koreink {
    /// Press xkb key `key` with the modifier keys `mods` (Linux key codes) held, then let go.
    pub fn tap_key_with(&mut self, key: u32, mods: &[u32]) {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        let time = u32::try_from(self.now().as_millis()).unwrap_or(u32::MAX);
        let mut seat_input = |code: u32, state: KeyState| {
            keyboard.input::<(), _>(
                self,
                Keycode::new(code),
                state,
                SERIAL_COUNTER.next_serial(),
                time,
                |_, _, _| FilterResult::Forward,
            );
        };
        for m in mods {
            seat_input(m + XKB_OFFSET, KeyState::Pressed);
        }
        seat_input(key, KeyState::Pressed);
        seat_input(key, KeyState::Released);
        for m in mods.iter().rev() {
            seat_input(m + XKB_OFFSET, KeyState::Released);
        }
    }

    /// Type `text` into the app in front. When the seat's keymap has a key for every character,
    /// each is typed with its key (and Shift), so apps without a text input get it too. Otherwise,
    /// such as Hebrew on a Latin keymap, the whole text goes through the app's text input, in one
    /// piece so its order is kept; an app without one gets only the characters that have keys.
    /// A new line is Enter.
    pub fn type_text(&mut self, text: &str, mods: &[u32]) {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        let mut keys = Vec::new();
        let mut missing = false;
        for ch in text.chars() {
            let sym = if ch == '\n' {
                Keysym::new(keysyms::KEY_Return)
            } else {
                xkb::utf32_to_keysym(u32::from(ch))
            };
            let found = keyboard.with_xkb_state(self, |ctx| {
                let xkb = ctx.xkb().lock().ok()?;
                let layout = xkb.active_layout();
                crate::sys::with_keymap(&xkb, |keymap| {
                    let (key, needs_shift) = seat_key(keymap, layout.0, sym)?;
                    let shift = if needs_shift {
                        Some(seat_key(keymap, layout.0, Keysym::new(keysyms::KEY_Shift_L))?.0)
                    } else {
                        None
                    };
                    Some((key, shift))
                })
            });
            match found {
                Some(k) => keys.push(k),
                None => missing = true,
            }
        }
        if missing && mods.is_empty() && self.commit_text(text) {
            return;
        }
        for (key, shift) in keys {
            let mut held: Vec<u32> = mods.to_vec();
            if let Some(shift) = shift {
                held.push(shift.raw() - XKB_OFFSET);
            }
            self.tap_key_with(key.raw(), &held);
        }
    }

    /// Send `text` to the focused app's text input, as an input method would. False when the app
    /// has no text input turned on.
    fn commit_text(&mut self, text: &str) -> bool {
        use smithay::wayland::text_input::TextInputSeat;
        let handle = self.seat.text_input();
        let mut sent = false;
        handle.with_active_text_input(|ti, _| {
            ti.commit_string(Some(text.to_owned()));
            sent = true;
        });
        if sent {
            handle.done(false);
        }
        sent
    }

    /// Type an on-screen key through the seat when an input method holds the keyboard grab.
    /// Returns false when the key should go to Smithay's handler (straight to the app).
    fn route_virtual_key(
        &mut self,
        client: &Client,
        id: ObjectId,
        time: u32,
        key: u32,
        pressed: bool,
    ) -> bool {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return false;
        };
        let typed = if pressed {
            let others = self.seat.input_method().keyboard_grabbed()
                && self.typing.grab_owner.as_ref() != Some(&client.id());
            let Some(sym) = others.then(|| self.typing.symbol(&id, key)).flatten() else {
                return false;
            };
            let Some(typed) = keyboard.with_xkb_state(self, |ctx| {
                let xkb = ctx.xkb().lock().ok()?;
                let layout = xkb.active_layout();
                crate::sys::with_keymap(&xkb, |keymap| {
                    let (key, needs_shift) = seat_key(keymap, layout.0, sym)?;
                    let shift = if needs_shift {
                        Some(seat_key(keymap, layout.0, Keysym::new(keysyms::KEY_Shift_L))?.0)
                    } else {
                        None
                    };
                    Some(Typed { key, shift })
                })
            }) else {
                return false;
            };
            if self.typing.pressed.insert((id, key), typed).is_some() {
                // Pressed twice without a release: drop the second press.
                return true;
            }
            typed
        } else {
            match self.typing.pressed.remove(&(id, key)) {
                Some(typed) => typed,
                None => return false,
            }
        };
        let mut seat_input = |code: Keycode, state: KeyState| {
            keyboard.input::<(), _>(
                self,
                code,
                state,
                SERIAL_COUNTER.next_serial(),
                time,
                |_, _, _| FilterResult::Forward,
            );
        };
        if pressed {
            if let Some(shift) = typed.shift {
                seat_input(shift, KeyState::Pressed);
            }
            seat_input(typed.key, KeyState::Pressed);
        } else {
            seat_input(typed.key, KeyState::Released);
            if let Some(shift) = typed.shift {
                seat_input(shift, KeyState::Released);
            }
        }
        true
    }
}

impl Dispatch<ZwpInputMethodV2, InputMethodUserData<Koreink>> for Koreink {
    fn request(
        state: &mut Koreink,
        client: &Client,
        resource: &ZwpInputMethodV2,
        request: zwp_input_method_v2::Request,
        data: &InputMethodUserData<Koreink>,
        dh: &DisplayHandle,
        data_init: &mut DataInit<'_, Koreink>,
    ) {
        if let zwp_input_method_v2::Request::GrabKeyboard { .. } = &request {
            state.typing.grab_owner = Some(client.id());
        }
        <InputMethodManagerState as Dispatch<
            ZwpInputMethodV2,
            InputMethodUserData<Koreink>,
            Koreink,
        >>::request(state, client, resource, request, data, dh, data_init);
    }

    fn destroyed(
        state: &mut Koreink,
        client: ClientId,
        resource: &ZwpInputMethodV2,
        data: &InputMethodUserData<Koreink>,
    ) {
        <InputMethodManagerState as Dispatch<
            ZwpInputMethodV2,
            InputMethodUserData<Koreink>,
            Koreink,
        >>::destroyed(state, client, resource, data);
    }
}

impl Dispatch<ZwpVirtualKeyboardV1, VirtualKeyboardUserData<Koreink>> for Koreink {
    fn request(
        state: &mut Koreink,
        client: &Client,
        resource: &ZwpVirtualKeyboardV1,
        request: zwp_virtual_keyboard_v1::Request,
        data: &VirtualKeyboardUserData<Koreink>,
        dh: &DisplayHandle,
        data_init: &mut DataInit<'_, Koreink>,
    ) {
        use zwp_virtual_keyboard_v1::Request as R;
        match &request {
            R::Keymap { format, fd, size } => {
                state.typing.keymap(resource.id(), *format, fd, *size);
            }
            R::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
            } => state.typing.modifiers(
                &resource.id(),
                *mods_depressed,
                *mods_latched,
                *mods_locked,
                *group,
            ),
            // The protocol does not call `state` an enum; Smithay reads 1 as pressed.
            R::Key {
                time,
                key,
                state: key_state,
            } => {
                if state.route_virtual_key(client, resource.id(), *time, *key, *key_state == 1) {
                    return;
                }
            }
            R::Destroy => state.typing.forget(&resource.id()),
            _ => {}
        }
        <VirtualKeyboardManagerState as Dispatch<
            ZwpVirtualKeyboardV1,
            VirtualKeyboardUserData<Koreink>,
            Koreink,
        >>::request(state, client, resource, request, data, dh, data_init);
    }

    fn destroyed(
        state: &mut Koreink,
        client: ClientId,
        resource: &ZwpVirtualKeyboardV1,
        data: &VirtualKeyboardUserData<Koreink>,
    ) {
        state.typing.forget(&resource.id());
        <VirtualKeyboardManagerState as Dispatch<
            ZwpVirtualKeyboardV1,
            VirtualKeyboardUserData<Koreink>,
            Koreink,
        >>::destroyed(state, client, resource, data);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    fn us() -> xkb::Keymap {
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        xkb::Keymap::new_from_names(
            &context,
            "",
            "",
            "us",
            "",
            None,
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        )
        .expect("us keymap")
    }

    /// Linux key code to xkb key code.
    fn k(linux: u32) -> Keycode {
        Keycode::new(linux + XKB_OFFSET)
    }

    #[test]
    fn plain_and_shifted_symbols_find_their_keys() {
        let map = us();
        let n = Keysym::new(keysyms::KEY_n);
        let h = Keysym::new(keysyms::KEY_H);
        let bang = Keysym::new(keysyms::KEY_exclam);
        assert_eq!(seat_key(&map, 0, n), Some((k(49), false)));
        assert_eq!(seat_key(&map, 0, h), Some((k(35), true)));
        assert_eq!(seat_key(&map, 0, bang), Some((k(2), true)));
        assert_eq!(
            seat_key(&map, 0, Keysym::new(keysyms::KEY_Shift_L)),
            Some((k(42), false))
        );
    }

    #[test]
    fn symbols_missing_from_the_seat_map_are_not_found() {
        let map = us();
        assert_eq!(
            seat_key(&map, 0, Keysym::new(keysyms::KEY_hebrew_aleph)),
            None
        );
        assert_eq!(seat_key(&map, 1, Keysym::new(keysyms::KEY_n)), None);
    }
}
