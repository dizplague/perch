use std::{
    cell::{Cell, RefCell},
    sync::mpsc::channel,
    thread::{self, JoinHandle},
    time::Duration,
};

use perch_core::{Result, input::KeyInput, settings::DoubleTapKey};
use windows::Win32::{
    Foundation::{LPARAM, LRESULT, WPARAM},
    System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
    UI::{
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, GetKeyState, GetKeyboardLayout, INPUT, INPUT_0, INPUT_KEYBOARD,
            KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, ToUnicodeEx, VIRTUAL_KEY,
            VK_BACK, VK_CAPITAL, VK_CONTROL, VK_DELETE, VK_DOWN, VK_INSERT, VK_LCONTROL, VK_LMENU,
            VK_LSHIFT, VK_LWIN, VK_MENU, VK_PRIOR, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN,
            VK_SHIFT, VK_V,
        },
        WindowsAndMessaging::{
            CallNextHookEx, GetMessageW, GetWindowThreadProcessId, HC_ACTION, KBDLLHOOKSTRUCT, MSG,
            PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL,
            WH_MOUSE_LL, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_QUIT, WM_RBUTTONDOWN,
            WM_SYSKEYDOWN,
        },
    },
};

use super::window::foreground;
use crate::failed;

/// Marks key presses sent by Perch, so that the hook ignores them.
const OWN_INPUT: usize = 0x5045_5243;

type Listener = Box<dyn Fn(KeyInput)>;

thread_local! {
    // Windows calls a low-level hook on the thread that installed it, so no sharing is needed.
    static LISTENER: RefCell<Option<Listener>> = const { RefCell::new(None) };
    static LAST_WINDOW: Cell<isize> = const { Cell::new(0) };
}

/// Listens to key presses and clicks in every program until dropped. It never changes them.
pub struct InputHook {
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

impl InputHook {
    /// `on_key` must return at once: Windows delays all typing while it runs.
    pub fn start(on_key: impl Fn(KeyInput) + Send + 'static) -> Result<Self> {
        let (sender, ready) = channel();
        let thread = thread::spawn(move || {
            LISTENER.set(Some(Box::new(on_key)));
            // SAFETY: the procedures have the required signature and exist as long as the program.
            // Both hooks are removed on this thread before it ends.
            unsafe {
                let module = GetModuleHandleW(None).ok().map(Into::into);
                let keyboard = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), module, 0);
                let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), module, 0);
                let error = keyboard.as_ref().err().or(mouse.as_ref().err()).cloned();
                let started = error.is_none();
                let _ = sender.send(error.map_or(Ok(GetCurrentThreadId()), Err));
                let mut message = MSG::default();
                while started && GetMessageW(&raw mut message, None, 0, 0).0 > 0 {}
                for hook in [keyboard, mouse].into_iter().flatten() {
                    let _ = UnhookWindowsHookEx(hook);
                }
            }
        });
        let thread_id = ready
            .recv()
            .map_err(|e| failed("Cannot listen for keys", e))?
            .map_err(|e| failed("Cannot listen for keys", e.message()))?;
        Ok(Self {
            thread_id,
            thread: Some(thread),
        })
    }
}

impl Drop for InputHook {
    fn drop(&mut self) {
        // SAFETY: posting to a thread needs no pointers. The thread is still running, because only
        // this message ends its loop.
        let posted = unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if posted.is_ok()
            && let Some(thread) = self.thread.take()
        {
            let _ = thread.join();
        }
    }
}

fn report(key: KeyInput) {
    LISTENER.with_borrow(|listener| {
        if let Some(listener) = listener {
            listener(key);
        }
    });
}

unsafe extern "system" fn keyboard_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION.cast_signed() {
        // SAFETY: for this code, Windows passes a valid KBDLLHOOKSTRUCT for the length of the call.
        let event = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        if event.dwExtraInfo != OWN_INPUT {
            let message = u32::try_from(wparam.0).unwrap_or_default();
            if let Some(key) = interpret(event, matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN)) {
                let window = foreground().0 as isize;
                if LAST_WINDOW.replace(window) != window {
                    report(KeyInput::Interrupt);
                }
                report(key);
            }
        }
    }
    // SAFETY: passes the unchanged arguments on, as every hook must.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

unsafe extern "system" fn mouse_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let message = u32::try_from(wparam.0).unwrap_or_default();
    if code == HC_ACTION.cast_signed()
        && matches!(message, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN)
    {
        report(KeyInput::Interrupt);
    }
    // SAFETY: passes the unchanged arguments on, as every hook must.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn is_down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: takes a plain number. The sign bit means "currently pressed".
    unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 }
}

fn interpret(event: &KBDLLHOOKSTRUCT, pressed: bool) -> Option<KeyInput> {
    let key = VIRTUAL_KEY(u16::try_from(event.vkCode).ok()?);
    let modifier = match key {
        VK_LCONTROL | VK_RCONTROL => Some(DoubleTapKey::Ctrl),
        VK_LSHIFT | VK_RSHIFT => Some(DoubleTapKey::Shift),
        VK_LMENU | VK_RMENU => Some(DoubleTapKey::Alt),
        _ => None,
    };
    if let Some(modifier) = modifier {
        return Some(if pressed {
            KeyInput::ModifierDown(modifier)
        } else {
            KeyInput::ModifierUp(modifier)
        });
    }
    if !pressed {
        return None;
    }
    let (ctrl, alt) = (is_down(VK_CONTROL), is_down(VK_MENU));
    // Ctrl and Alt together are AltGr, which types characters on many layouts.
    if ctrl != alt || is_down(VK_LWIN) || is_down(VK_RWIN) {
        return Some(KeyInput::Interrupt);
    }
    match key {
        VK_BACK => return Some(KeyInput::Backspace),
        VK_INSERT | VK_DELETE => return Some(KeyInput::Interrupt),
        k if (VK_PRIOR.0..=VK_DOWN.0).contains(&k.0) => return Some(KeyInput::Interrupt),
        _ => {}
    }
    match typed_character(event, ctrl && alt)? {
        c if c.is_control() => Some(KeyInput::Interrupt),
        c => Some(KeyInput::Char(c)),
    }
}

/// The character this key types with the active window's keyboard layout.
fn typed_character(event: &KBDLLHOOKSTRUCT, alt_gr: bool) -> Option<char> {
    /// Do not change the state of accent keys, which would disturb the user's typing.
    const KEEP_STATE: u32 = 0x4;
    let mut state = [0u8; 256];
    let mut press = |key: VIRTUAL_KEY, down: bool| state[usize::from(key.0)] = u8::from(down) << 7;
    press(VK_SHIFT, is_down(VK_SHIFT));
    press(VK_CONTROL, alt_gr);
    press(VK_MENU, alt_gr);
    let mut buffer = [0u16; 8];
    // SAFETY: the arrays have the sizes the signature requires, and a null window is allowed.
    let length = unsafe {
        state[usize::from(VK_CAPITAL.0)] = u8::from(GetKeyState(i32::from(VK_CAPITAL.0)) & 1 != 0);
        let layout = GetKeyboardLayout(GetWindowThreadProcessId(foreground(), None));
        ToUnicodeEx(
            event.vkCode,
            event.scanCode,
            &state,
            &mut buffer,
            KEEP_STATE,
            Some(layout),
        )
    };
    let length = usize::try_from(length).ok()?;
    char::decode_utf16(buffer[..length.min(8)].iter().copied())
        .next()?
        .ok()
}

fn key_event(key: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                dwFlags: flags,
                dwExtraInfo: OWN_INPUT,
                ..Default::default()
            },
        },
    }
}

fn press(key: VIRTUAL_KEY) -> [INPUT; 2] {
    [
        key_event(key, KEYBD_EVENT_FLAGS(0)),
        key_event(key, KEYEVENTF_KEYUP),
    ]
}

fn send(events: &[INPUT]) {
    let size = i32::try_from(size_of::<INPUT>()).unwrap_or_default();
    // SAFETY: `size` is the size of each element of the slice.
    let sent = unsafe { SendInput(events, size) };
    if sent as usize != events.len() {
        log::warn!("Windows accepted {sent} of {} key events", events.len());
    }
}

/// Keys the user is still holding would turn our input into a different shortcut.
fn release_modifiers() -> Vec<INPUT> {
    [
        VK_LSHIFT,
        VK_RSHIFT,
        VK_LCONTROL,
        VK_RCONTROL,
        VK_LMENU,
        VK_RMENU,
        VK_LWIN,
        VK_RWIN,
    ]
    .into_iter()
    .filter(|key| is_down(*key))
    .map(|key| key_event(key, KEYEVENTF_KEYUP))
    .collect()
}

/// Presses Ctrl+V in the active window.
pub fn send_paste() {
    let mut events = release_modifiers();
    events.push(key_event(VK_CONTROL, KEYBD_EVENT_FLAGS(0)));
    events.extend(press(VK_V));
    events.push(key_event(VK_CONTROL, KEYEVENTF_KEYUP));
    send(&events);
}

/// Deletes `count` typed characters, then pastes.
pub fn replace_typed(count: usize) {
    let mut events = release_modifiers();
    events.extend(std::iter::repeat_n(press(VK_BACK), count).flatten());
    send(&events);
    // Give slow programs a moment to handle the deletions.
    thread::sleep(Duration::from_millis(30));
    send_paste();
}
