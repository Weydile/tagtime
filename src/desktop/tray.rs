use std::{
    error::Error,
    sync::mpsc::{self, Receiver},
};

use eframe::egui::{self, ViewportCommand};
use raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle};
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem},
};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE, WM_PAINT},
};

enum Action {
    Open,
    Exit,
}

pub struct Tray {
    _icon: TrayIcon,
    actions: Receiver<Action>,
    hidden: bool,
    exiting: bool,
}

impl Tray {
    pub fn new(context: &eframe::CreationContext<'_>) -> Result<Self, Box<dyn Error>> {
        let RawWindowHandle::Win32(window) = context.window_handle()?.as_raw() else {
            return Err(HandleError::NotSupported.into());
        };
        let hwnd = window.hwnd.get();
        let icon = Icon::from_resource(1, Some((32, 32)))?;
        let menu = Menu::new();
        let open = MenuItem::new("Открыть", true, None);
        let exit = MenuItem::new("Выход", true, None);
        menu.append_items(&[&open, &exit])?;
        let tray = TrayIconBuilder::new()
            .with_icon(icon)
            .with_tooltip("Tagtime")
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()?;

        let (send, actions) = mpsc::channel();
        let dispatch = move |action| {
            let exit = matches!(action, Action::Exit);
            if send.send(action).is_ok() {
                // A normal repaint request can be deferred while the window is hidden.
                // Queue a window message so winit runs the update even in the tray.
                unsafe {
                    let hwnd = hwnd as HWND;
                    if exit {
                        PostMessageW(hwnd, WM_CLOSE, 0, 0);
                    }
                    PostMessageW(hwnd, WM_PAINT, 0, 0);
                }
            }
        };
        let open_from_icon = dispatch.clone();
        TrayIconEvent::set_event_handler(Some(move |event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                open_from_icon(Action::Open);
            }
        }));
        let open_id = open.id().clone();
        let exit_id = exit.id().clone();
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            if event.id == open_id {
                dispatch(Action::Open);
            } else if event.id == exit_id {
                dispatch(Action::Exit);
            }
        }));

        Ok(Self {
            _icon: tray,
            actions,
            hidden: false,
            exiting: false,
        })
    }

    pub fn update(&mut self, ctx: &egui::Context) -> bool {
        for action in self.actions.try_iter() {
            match action {
                Action::Open => {
                    self.hidden = false;
                    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(ViewportCommand::Focus);
                }
                Action::Exit => {
                    self.exiting = true;
                    return false;
                }
            }
        }

        if !self.exiting && ctx.input(|input| input.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            self.hidden = true;
        }

        !self.hidden && !self.exiting
    }
}
