use crate::keybindings::{TabBinding, TabCommand, TabKeybindings};
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::GetForegroundWindow},
};

const FIRST: i32 = 0x5100;

fn chord(binding: &TabBinding) -> Option<(u32, u32)> {
    let stroke = binding.keystroke();
    let m = stroke.modifiers;
    let mut flags = MOD_NOREPEAT;
    if m.alt {
        flags |= MOD_ALT
    }
    if m.control {
        flags |= MOD_CONTROL
    }
    if m.shift {
        flags |= MOD_SHIFT
    }
    if m.platform {
        flags |= MOD_WIN
    }
    let key = stroke.key.as_str();
    let vk = match key {
        "tab" => VK_TAB,
        "space" => VK_SPACE,
        "enter" => VK_RETURN,
        "escape" => VK_ESCAPE,
        "backspace" => VK_BACK,
        "delete" => VK_DELETE,
        "insert" => VK_INSERT,
        "home" => VK_HOME,
        "end" => VK_END,
        "up" => VK_UP,
        "down" => VK_DOWN,
        "left" => VK_LEFT,
        "right" => VK_RIGHT,
        "pageup" => VK_PRIOR,
        "pagedown" => VK_NEXT,
        _ if key.len() > 1 && key.starts_with('f') => {
            let n = key[1..].parse::<u16>().ok()?;
            if !(1..=20).contains(&n) || n == 12 {
                return None;
            }
            VK_F1 + n - 1
        }
        _ => {
            let unit = key.encode_utf16().next()?;
            if key.encode_utf16().count() != 1 {
                return None;
            }
            let mapped = unsafe { VkKeyScanW(unit) };
            if mapped < 0 || mapped & 0x600 != 0 {
                return None;
            }
            if mapped & 0x100 != 0 {
                flags |= MOD_SHIFT
            }
            mapped as u16 & 255
        }
    };
    if flags & (MOD_ALT | MOD_CONTROL | MOD_WIN) == 0 && !(VK_F1..=VK_F20).contains(&vk) {
        return None;
    }
    Some((flags, u32::from(vk)))
}

struct Active {
    host: HWND,
    pid: u32,
    bindings: TabKeybindings,
    registered: HashMap<i32, TabCommand>,
    pending: VecDeque<TabCommand>,
}
impl Drop for Active {
    fn drop(&mut self) {
        for &id in self.registered.keys() {
            unsafe {
                UnregisterHotKey(self.host, id);
            }
        }
    }
}
thread_local! {static ACTIVE:RefCell<Option<Active>>=const {RefCell::new(None)};}

pub(super) fn clear(host: HWND) {
    ACTIVE.with_borrow_mut(|state| {
        if state.as_ref().is_some_and(|s| s.host == host) {
            *state = None;
        }
    });
}

pub(super) fn receive(host: HWND, id: i32) -> bool {
    ACTIVE.with_borrow_mut(|state| {
        let Some(s) = state.as_mut() else {
            return false;
        };
        if s.host != host || unsafe { GetForegroundWindow() } != host {
            return false;
        }
        let Some(&command) = s.registered.get(&id) else {
            return false;
        };
        if s.pending.len() < 16 {
            s.pending.push_back(command);
        }
        true
    })
}

pub(super) fn poll(
    host: HWND,
    pid: Option<u32>,
    bindings: &TabKeybindings,
) -> Option<(u32, TabCommand)> {
    let Some(pid) = pid else {
        clear(host);
        return None;
    };
    ACTIVE.with_borrow_mut(|state| {
        if let Some(s) = state.as_mut()
            && s.host == host
            && s.pid == pid
            && &s.bindings == bindings
        {
            return s.pending.pop_front().map(|command| (pid, command));
        }
        *state = None;
        let mut active = Active {
            host,
            pid,
            bindings: bindings.clone(),
            registered: HashMap::new(),
            pending: VecDeque::new(),
        };
        let mut id = FIRST;
        for command in TabCommand::all().filter(|c| {
            !matches!(
                c,
                TabCommand::Quit | TabCommand::Group(_) | TabCommand::Instance(_)
            )
        }) {
            for binding in bindings.bindings(command) {
                if let Some((flags, vk)) = chord(binding)
                    && id < 0xbfff
                {
                    if unsafe { RegisterHotKey(host, id, flags, vk) } != 0 {
                        active.registered.insert(id, command);
                    }
                    id += 1;
                }
            }
        }
        *state = Some(active);
        None
    })
}

#[test]
fn windows_game_keyboard_defaults() {
    let bindings = TabKeybindings::default();
    for (cmd, modifier, key) in [
        (TabCommand::Next, MOD_CONTROL, VK_TAB),
        (TabCommand::Previous, MOD_CONTROL | MOD_SHIFT, VK_TAB),
        (TabCommand::FocusTabBar, MOD_CONTROL | MOD_ALT, VK_M),
        (TabCommand::Palette, MOD_CONTROL | MOD_SHIFT, VK_P),
    ] {
        assert_eq!(
            chord(bindings.binding(cmd).unwrap()),
            Some((modifier | MOD_NOREPEAT, key as u32))
        );
    }
}
