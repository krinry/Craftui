use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use craftui_core::{CraftError, KeyEvent, Result};
pub use craftui_core::{GlobalShortcut, SystemTrayBackend, TrayMenuItem};
use winit::event_loop::EventLoopProxy;
use winit::window::WindowId;

use crate::events::DesktopUserEvent;

type TrayActionCb = Rc<RefCell<Box<dyn FnMut()>>>;

struct ShortcutEntry {
    spec: GlobalShortcut,
    callback: TrayActionCb,
    #[cfg(feature = "global-hotkeys")]
    hotkey_id: Option<u32>,
}

#[derive(Default)]
struct TrayState {
    tooltip: String,
    visible: bool,
    menu: Vec<TrayMenuItem>,
    menu_callbacks: HashMap<String, TrayActionCb>,
    shortcuts: Vec<ShortcutEntry>,
    hidden_windows: HashSet<WindowId>,
    #[cfg(feature = "native-tray")]
    native_tray: Option<tray_icon::TrayIcon>,
    #[cfg(feature = "native-tray")]
    menu_id_map: HashMap<String, String>,
    #[cfg(feature = "global-hotkeys")]
    hotkey_manager: Option<global_hotkey::GlobalHotKeyManager>,
}

/// Cloneable handle managing the desktop system tray menu, window show/hide toggles, and global shortcuts.
#[derive(Clone, Default)]
pub struct SystemTrayHandle {
    state: Rc<RefCell<TrayState>>,
    proxy: Option<EventLoopProxy<DesktopUserEvent>>,
}

impl SystemTrayHandle {
    pub(crate) fn with_proxy(proxy: EventLoopProxy<DesktopUserEvent>) -> Self {
        #[cfg(feature = "native-tray")]
        {
            let proxy_menu = proxy.clone();
            muda::MenuEvent::set_event_handler(Some(move |ev: muda::MenuEvent| {
                let _ = proxy_menu.send_event(DesktopUserEvent::TrayMenuClicked(ev.id().0.clone()));
            }));
        }
        #[cfg(feature = "global-hotkeys")]
        {
            let proxy_hk = proxy.clone();
            global_hotkey::GlobalHotKeyEvent::set_event_handler(Some(
                move |ev: global_hotkey::GlobalHotKeyEvent| {
                    if ev.state() == global_hotkey::HotKeyState::Pressed {
                        let _ = proxy_hk.send_event(DesktopUserEvent::GlobalHotkeyFired(ev.id()));
                    }
                },
            ));
        }
        Self {
            state: Rc::new(RefCell::new(TrayState::default())),
            proxy: Some(proxy),
        }
    }

    /// Create an in-memory handle for headless tests without a `winit` event loop.
    pub fn in_memory() -> Self {
        Self::default()
    }

    pub fn set_tooltip(&self, tooltip: impl Into<String>) {
        let tip = tooltip.into();
        let mut st = self.state.borrow_mut();
        st.tooltip = tip.clone();
        #[cfg(feature = "native-tray")]
        if let Some(ref tray) = st.native_tray {
            let _ = tray.set_tooltip(Some(tip));
        }
    }

    pub fn tooltip(&self) -> String {
        self.state.borrow().tooltip.clone()
    }

    pub fn set_visible(&self, visible: bool) {
        let mut st = self.state.borrow_mut();
        st.visible = visible;
        #[cfg(feature = "native-tray")]
        if let Some(ref tray) = st.native_tray {
            let _ = tray.set_visible(visible);
        }
    }

    pub fn is_visible(&self) -> bool {
        self.state.borrow().visible
    }

    pub fn set_menu(&self, items: Vec<TrayMenuItem>) {
        let mut st = self.state.borrow_mut();
        st.menu = items.clone();
        #[cfg(feature = "native-tray")]
        if st.native_tray.is_some() {
            let (menu, id_map) = build_muda_menu(&items);
            st.menu_id_map = id_map;
            if let Some(ref tray) = st.native_tray {
                tray.set_menu(Some(Box::new(menu)));
            }
        }
    }

    pub fn menu(&self) -> Vec<TrayMenuItem> {
        self.state.borrow().menu.clone()
    }

    pub fn on_menu_select(&self, item_id: impl Into<String>, cb: impl FnMut() + 'static) {
        self.state
            .borrow_mut()
            .menu_callbacks
            .insert(item_id.into(), Rc::new(RefCell::new(Box::new(cb))));
    }

    /// Trigger a tray menu item callback by ID (returns false if disabled, separator, or unbound).
    pub fn trigger_menu_item(&self, item_id: &str) -> bool {
        let enabled = self
            .state
            .borrow()
            .menu
            .iter()
            .find(|m| m.id == item_id)
            .is_none_or(|m| m.enabled && !m.is_separator);
        if !enabled {
            return false;
        }
        let cb = self.state.borrow().menu_callbacks.get(item_id).cloned();
        if let Some(cb) = cb {
            (cb.borrow_mut())();
            true
        } else {
            false
        }
    }

    pub fn show_window(&self, id: WindowId) -> Result<()> {
        self.set_window_visible(id, true)
    }

    pub fn hide_window(&self, id: WindowId) -> Result<()> {
        self.set_window_visible(id, false)
    }

    pub fn toggle_window(&self, id: WindowId) -> Result<()> {
        let next_visible = self.state.borrow().hidden_windows.contains(&id);
        self.set_window_visible(id, next_visible)
    }

    pub fn is_window_hidden(&self, id: WindowId) -> bool {
        self.state.borrow().hidden_windows.contains(&id)
    }

    fn set_window_visible(&self, id: WindowId, visible: bool) -> Result<()> {
        {
            let mut st = self.state.borrow_mut();
            if visible {
                st.hidden_windows.remove(&id);
            } else {
                st.hidden_windows.insert(id);
            }
        }
        if let Some(ref proxy) = self.proxy {
            proxy
                .send_event(DesktopUserEvent::SetWindowVisible(id, visible))
                .map_err(|e| {
                    CraftError::Platform(format!("failed queuing SetWindowVisible: {e}"))
                })?;
        }
        Ok(())
    }

    pub fn register_shortcut(&self, shortcut: GlobalShortcut, cb: impl FnMut() + 'static) {
        let mut st = self.state.borrow_mut();
        st.shortcuts.retain(|s| s.spec.id != shortcut.id);
        #[cfg(feature = "global-hotkeys")]
        let hotkey_id = {
            if st.hotkey_manager.is_none() {
                st.hotkey_manager = global_hotkey::GlobalHotKeyManager::new().ok();
            }
            if let (Some(mgr), Some(hk)) = (
                st.hotkey_manager.as_ref(),
                global_shortcut_to_hotkey(&shortcut),
            ) {
                mgr.register(hk).ok().map(|_| hk.id())
            } else {
                None
            }
        };
        st.shortcuts.push(ShortcutEntry {
            spec: shortcut,
            callback: Rc::new(RefCell::new(Box::new(cb))),
            #[cfg(feature = "global-hotkeys")]
            hotkey_id,
        });
    }

    /// Dispatch an OS-wide global hotkey event by numeric hotkey ID.
    pub fn dispatch_global_hotkey_id(&self, #[allow(unused_variables)] hotkey_id: u32) -> bool {
        #[cfg(feature = "global-hotkeys")]
        {
            let matched = self
                .state
                .borrow()
                .shortcuts
                .iter()
                .find(|entry| entry.hotkey_id == Some(hotkey_id))
                .map(|entry| entry.callback.clone());
            if let Some(cb) = matched {
                (cb.borrow_mut())();
                return true;
            }
        }
        false
    }

    pub fn unregister_shortcut(&self, id: &str) -> bool {
        let mut st = self.state.borrow_mut();
        let before = st.shortcuts.len();
        st.shortcuts.retain(|s| s.spec.id != id);
        st.shortcuts.len() != before
    }

    pub fn shortcuts(&self) -> Vec<GlobalShortcut> {
        self.state
            .borrow()
            .shortcuts
            .iter()
            .map(|s| s.spec.clone())
            .collect()
    }

    /// Match a keyboard event against registered shortcuts; consumes matching repeats without re-invoking.
    pub fn dispatch_key_event(&self, ev: &KeyEvent) -> bool {
        let matched = self
            .state
            .borrow()
            .shortcuts
            .iter()
            .find(|entry| entry.spec.matches_chord(ev))
            .map(|entry| entry.callback.clone());
        let Some(cb) = matched else {
            return false;
        };
        if !ev.repeat {
            (cb.borrow_mut())();
        }
        true
    }

    /// Attempt to materialize a real OS system tray icon (`tray-icon` + `muda`).
    /// Returns `Ok(false)` on headless environments without a tray service or when `native-tray` is off.
    pub fn activate_native_tray(&self, rgba_icon: Option<(Vec<u8>, u32, u32)>) -> Result<bool> {
        #[cfg(feature = "native-tray")]
        {
            let (tooltip, menu_items) = {
                let st = self.state.borrow();
                (st.tooltip.clone(), st.menu.clone())
            };
            let (menu, id_map) = build_muda_menu(&menu_items);
            let mut builder = tray_icon::TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_tooltip(tooltip);
            if let Some((rgba, w, h)) = rgba_icon {
                let icon = tray_icon::Icon::from_rgba(rgba, w, h)
                    .map_err(|e| CraftError::Platform(format!("invalid tray RGBA icon: {e}")))?;
                builder = builder.with_icon(icon);
            }
            match builder.build() {
                Ok(tray) => {
                    let mut st = self.state.borrow_mut();
                    st.menu_id_map = id_map;
                    st.native_tray = Some(tray);
                    st.visible = true;
                    Ok(true)
                }
                Err(err) => {
                    tracing::warn!("native OS tray unavailable, keeping in-memory state: {err}");
                    Ok(false)
                }
            }
        }
        #[cfg(not(feature = "native-tray"))]
        {
            let _ = rgba_icon;
            Ok(false)
        }
    }
}

#[cfg(feature = "native-tray")]
pub(crate) fn build_muda_menu(items: &[TrayMenuItem]) -> (muda::Menu, HashMap<String, String>) {
    let menu = muda::Menu::new();
    let mut id_map = HashMap::new();
    for item in items {
        if item.is_separator {
            let _ = menu.append(&muda::PredefinedMenuItem::separator());
            continue;
        }
        let mid = muda::MenuId::new(&item.id);
        id_map.insert(mid.0.clone(), item.id.clone());
        let mi = muda::MenuItem::with_id(mid, &item.label, item.enabled, None);
        let _ = menu.append(&mi);
    }
    (menu, id_map)
}

/// Synchronize declarative `MenuBar` specs (`"Menu:Item1,Item2"`) to the OS native menu bar
/// (`NSMenu` on macOS via `muda::Menu::init_for_nsapp()`).
#[cfg(feature = "native-tray")]
pub fn build_native_menu_bar(menu_specs: &[String]) -> muda::Menu {
    let bar = muda::Menu::new();
    for spec in menu_specs {
        let Some((title, items_csv)) = spec.split_once(':') else {
            continue;
        };
        let sub = muda::Submenu::new(title.trim(), true);
        for raw_item in items_csv.split(',') {
            let label = raw_item.trim();
            if label.is_empty() {
                continue;
            }
            if label == "---" || label == "-" {
                let _ = sub.append(&muda::PredefinedMenuItem::separator());
                continue;
            }
            let item_id = format!("{}/{}", title.trim(), label);
            let mi = muda::MenuItem::with_id(item_id, label, true, None);
            let _ = sub.append(&mi);
        }
        let _ = bar.append(&sub);
    }
    #[cfg(target_os = "macos")]
    bar.init_for_nsapp();
    bar
}

#[cfg(feature = "global-hotkeys")]
fn global_shortcut_to_hotkey(shortcut: &GlobalShortcut) -> Option<global_hotkey::hotkey::HotKey> {
    use craftui_core::KeyCode;
    use global_hotkey::hotkey::{Code, HotKey, Modifiers as HkMods};
    let mut mods = HkMods::empty();
    if shortcut.modifiers.shift {
        mods |= HkMods::SHIFT;
    }
    if shortcut.modifiers.ctrl {
        mods |= HkMods::CONTROL;
    }
    if shortcut.modifiers.alt {
        mods |= HkMods::ALT;
    }
    if shortcut.modifiers.super_key {
        mods |= HkMods::META;
    }
    let code = match &shortcut.key {
        KeyCode::KeyA => Code::KeyA,
        KeyCode::KeyB => Code::KeyB,
        KeyCode::KeyC => Code::KeyC,
        KeyCode::KeyD => Code::KeyD,
        KeyCode::KeyE => Code::KeyE,
        KeyCode::KeyF => Code::KeyF,
        KeyCode::KeyG => Code::KeyG,
        KeyCode::KeyH => Code::KeyH,
        KeyCode::KeyI => Code::KeyI,
        KeyCode::KeyJ => Code::KeyJ,
        KeyCode::KeyK => Code::KeyK,
        KeyCode::KeyL => Code::KeyL,
        KeyCode::KeyM => Code::KeyM,
        KeyCode::KeyN => Code::KeyN,
        KeyCode::KeyO => Code::KeyO,
        KeyCode::KeyP => Code::KeyP,
        KeyCode::KeyQ => Code::KeyQ,
        KeyCode::KeyR => Code::KeyR,
        KeyCode::KeyS => Code::KeyS,
        KeyCode::KeyT => Code::KeyT,
        KeyCode::KeyU => Code::KeyU,
        KeyCode::KeyV => Code::KeyV,
        KeyCode::KeyW => Code::KeyW,
        KeyCode::KeyX => Code::KeyX,
        KeyCode::KeyY => Code::KeyY,
        KeyCode::KeyZ => Code::KeyZ,
        KeyCode::Digit0 => Code::Digit0,
        KeyCode::Digit1 => Code::Digit1,
        KeyCode::Digit2 => Code::Digit2,
        KeyCode::Digit3 => Code::Digit3,
        KeyCode::Digit4 => Code::Digit4,
        KeyCode::Digit5 => Code::Digit5,
        KeyCode::Digit6 => Code::Digit6,
        KeyCode::Digit7 => Code::Digit7,
        KeyCode::Digit8 => Code::Digit8,
        KeyCode::Digit9 => Code::Digit9,
        KeyCode::Space => Code::Space,
        KeyCode::Enter => Code::Enter,
        KeyCode::Escape => Code::Escape,
        KeyCode::Tab => Code::Tab,
        KeyCode::F1 => Code::F1,
        KeyCode::F2 => Code::F2,
        KeyCode::F3 => Code::F3,
        KeyCode::F4 => Code::F4,
        KeyCode::F5 => Code::F5,
        KeyCode::F6 => Code::F6,
        KeyCode::F7 => Code::F7,
        KeyCode::F8 => Code::F8,
        KeyCode::F9 => Code::F9,
        KeyCode::F10 => Code::F10,
        KeyCode::F11 => Code::F11,
        KeyCode::F12 => Code::F12,
        _ => return None,
    };
    Some(HotKey::new(Some(mods), code))
}
