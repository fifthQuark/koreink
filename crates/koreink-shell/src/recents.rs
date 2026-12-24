// SPDX-License-Identifier: MIT OR Apache-2.0
//! Recents (docs/04, "Recents"; D76): a plain list of the open apps, each with its icon, its
//! window's title and Close. Live thumbnails would cost a full redraw. Tapping a row brings the
//! app to the front. Opened by the `recents` gesture action and Super+Tab.

use std::cell::RefCell;
use std::rc::Rc;

use gtk4::gio;
use gtk4::prelude::*;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use koreink_text::{Text, tr};
use serde_json::json;

use crate::control::{State, Window};
use crate::shell::{SHELL_APP_ID, send};
use crate::ui::{Group, Ui};

/// The panel.
pub struct Recents {
    text: Rc<Text>,
    window: gtk4::ApplicationWindow,
    ui: RefCell<Ui>,
    windows: RefCell<Vec<Window>>,
}

impl std::fmt::Debug for Recents {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Recents").finish_non_exhaustive()
    }
}

/// The open apps' windows, without the shell's own, the one in front first.
fn listed(all: &[Window]) -> Vec<Window> {
    let mut w: Vec<Window> = all
        .iter()
        .filter(|w| w.app_id != SHELL_APP_ID && !w.app_id.is_empty())
        .cloned()
        .collect();
    w.sort_by_key(|w| !w.focused);
    w
}

impl Recents {
    /// The panel, not shown yet.
    pub fn new(app: &gtk4::Application, text: Rc<Text>, ui: Ui) -> Rc<Recents> {
        let window = gtk4::ApplicationWindow::builder()
            .application(app)
            .title(tr!(text, "shell-recents-title"))
            .decorated(false)
            .build();
        window.add_css_class("koreink");
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace(Some("koreink-recents"));
        for edge in [Edge::Top, Edge::Left, Edge::Right] {
            window.set_anchor(edge, true);
        }
        window.set_keyboard_mode(KeyboardMode::OnDemand);
        Rc::new(Recents {
            text,
            window,
            ui: RefCell::new(ui),
            windows: RefCell::new(Vec::new()),
        })
    }

    /// Use these components from now on.
    pub fn set_ui(self: &Rc<Self>, ui: Ui) {
        *self.ui.borrow_mut() = ui;
        if self.is_open() {
            self.draw();
        }
    }

    /// True while shown.
    pub fn is_open(&self) -> bool {
        self.window.is_visible()
    }

    /// Show or hide.
    pub fn toggle(self: &Rc<Self>) {
        if self.is_open() {
            self.window.set_visible(false);
        } else {
            self.draw();
            self.window.present();
        }
    }

    /// A new state: the list follows the windows while shown.
    pub fn update(self: &Rc<Self>, s: &State) {
        let now = listed(&s.windows);
        let changed = *self.windows.borrow() != now;
        self.windows.replace(now);
        if changed && self.is_open() {
            self.draw();
        }
    }

    fn draw(self: &Rc<Self>) {
        let ui = self.ui.borrow().clone();
        let t = &self.text;
        let gap = ui.tokens.gap as i32;
        let col = gtk4::Box::new(gtk4::Orientation::Vertical, gap * 2);
        col.add_css_class("ki-message");
        let top = gtk4::Box::new(gtk4::Orientation::Horizontal, gap);
        let title = ui.heading(&tr!(t, "shell-recents-title"));
        title.add_css_class("ki-message-title");
        title.set_hexpand(true);
        title.set_xalign(0.0);
        top.append(&title);
        let close = ui.icon_button("x", &tr!(t, "shell-recents-close"));
        let me = Rc::clone(self);
        close.connect_clicked(move |_| me.window.set_visible(false));
        top.append(&close);
        col.append(&top);
        let windows = self.windows.borrow().clone();
        if windows.is_empty() {
            col.append(&ui.paragraph(&tr!(t, "shell-recents-none")));
        } else {
            let rows = windows
                .iter()
                .take(8)
                .map(|w| self.row(&ui, w).upcast())
                .collect();
            col.append(&ui.list(vec![Group {
                heading: None,
                rows,
            }]));
            if windows.len() > 8 {
                col.append(&ui.paragraph(&tr!(t, "shell-recents-more", count = windows.len() - 8)));
            }
        }
        self.window.set_child(Some(&col));
    }

    /// One app: its icon and title, which bring it to the front, and Close.
    fn row(self: &Rc<Self>, ui: &Ui, w: &Window) -> gtk4::Box {
        let t = &self.text;
        let row = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
        let file = format!("{}.desktop", w.app_id); // text-check: not for people (a file name)
        let info = gio::AppInfo::all()
            .into_iter()
            .find(|a| a.id().is_some_and(|id| id == file));
        let name = info
            .as_ref()
            .map(|i| i.display_name().to_string())
            .unwrap_or_else(|| w.app_id.clone());
        let shown = if w.title.is_empty() {
            name.clone()
        } else {
            w.title.clone()
        };
        let open = gtk4::Button::new();
        open.add_css_class("ki-row");
        open.set_hexpand(true);
        let inner = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
        let theme = gtk4::gdk::Display::default().map(|d| gtk4::IconTheme::for_display(&d));
        let image = match (info.as_ref().and_then(|i| i.icon()), theme) {
            (Some(i), Some(theme)) if theme.has_gicon(&i) => {
                let image = gtk4::Image::from_gicon(&i);
                image.set_pixel_size(ui.px(6.0));
                image
            }
            _ => ui.icon("squares-four", 6.0),
        };
        ui.decorative(&image);
        inner.append(&image);
        let words = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        words.set_valign(gtk4::Align::Center);
        let l = ui.text_label(&shown);
        l.set_xalign(0.0);
        l.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        if w.focused {
            l.add_css_class("ki-heading");
        }
        words.append(&l);
        if shown != name {
            let n = ui.text_label(&name);
            n.set_xalign(0.0);
            n.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            words.append(&n);
        }
        inner.append(&words);
        open.set_child(Some(&inner));
        ui.named(&open, &tr!(t, "shell-recents-open", name = shown.clone()));
        let me = Rc::clone(self);
        let app = w.app_id.clone();
        open.connect_clicked(move |_| {
            send(&me.text, &json!({"cmd": "focus", "app_id": app}));
            me.window.set_visible(false);
        });
        row.append(&open);
        let close = ui.icon_button("x", &tr!(t, "shell-recents-close-app", name = shown));
        close.set_valign(gtk4::Align::Center);
        close.set_margin_end(ui.tokens.gap as i32);
        let me = Rc::clone(self);
        let app = w.app_id.clone();
        close.connect_clicked(move |_| {
            send(&me.text, &json!({"cmd": "close", "app_id": app}));
        });
        row.append(&close);
        row
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shell_is_left_out_and_the_front_app_comes_first() {
        let w = |a: &str, f: bool| Window {
            app_id: a.into(),
            title: String::new(),
            focused: f,
        };
        let got = listed(&[w("org.a", false), w(SHELL_APP_ID, false), w("org.b", true)]);
        let ids: Vec<&str> = got.iter().map(|w| w.app_id.as_str()).collect();
        assert_eq!(ids, ["org.b", "org.a"]);
    }
}
