// SPDX-License-Identifier: MIT OR Apache-2.0
//! The permission dialog (docs/18, "Permissions"; docs/design `AskPassword`): the shell is
//! polkit's authentication agent for the session, so anything that changes the device (an
//! install, an update, a user, the PIN, a saved Wi-Fi network) asks here, in plain words, for the
//! password of someone allowed to do it.
//!
//! The dialog is a layer surface of the shell named [`NAMESPACE`]. While it is up, the
//! compositor gives it every touch and key and hides other programs' surfaces that could cover
//! it, so an app can neither imitate, press nor read it.
//!
//! **The shell never checks a password itself.** It passes what is typed to polkit's own
//! helper, `polkit-agent-helper-1`, which asks PAM and tells polkit the answer. The same dialog
//! asks for a PIN where a PIN is enough, such as pairing a phone (`docs/22`), through [`Ask`].

use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{gio, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use koreink_text::{Text, tr};

use crate::people::{self, Person};
use crate::ui::Ui;

/// The dialog's layer surface. The compositor keeps it on top and gives it all input.
pub const NAMESPACE: &str = "koreink-permission";
/// Where the shell offers polkit its agent.
const AGENT_PATH: &str = "/org/koreink/PolkitAgent";
/// polkit's helper, which checks the password and answers polkit.
const HELPER: &str = "/usr/lib/polkit-1/polkit-agent-helper-1"; // text-check: not for people (a path)
/// polkit's helper as a socket service, used first where it runs (polkit 124 and later).
const HELPER_SOCKET: &str = "/run/polkit/agent-helper.socket"; // text-check: not for people (a path)

const AGENT_XML: &str = r#"<node>
  <interface name="org.freedesktop.PolicyKit1.AuthenticationAgent">
    <method name="BeginAuthentication">
      <arg type="s" name="action_id" direction="in"/>
      <arg type="s" name="message" direction="in"/>
      <arg type="s" name="icon_name" direction="in"/>
      <arg type="a{ss}" name="details" direction="in"/>
      <arg type="s" name="cookie" direction="in"/>
      <arg type="a(sa{sv})" name="identities" direction="in"/>
    </method>
    <method name="CancelAuthentication">
      <arg type="s" name="cookie" direction="in"/>
    </method>
  </interface>
</node>"#;

/// Answers what was typed for a person: told `None` when it worked, or the line to show.
pub type Answer = Rc<dyn Fn(&Person, String, Rc<dyn Fn(Option<String>)>)>;

/// What the dialog asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Secret {
    /// A password, typed with the keyboard.
    Password,
    /// A PIN, on the PIN pad.
    Pin,
}

/// One question for the dialog.
pub struct Ask {
    /// The question, such as "Install Chess?".
    pub title: String,
    /// What allowing it does, in plain words.
    pub words: String,
    /// Who may allow it; the person chooses when there is more than one.
    pub who: Vec<Person>,
    /// Password or PIN.
    pub secret: Secret,
    /// The main button's name, such as Install.
    pub button: String,
    /// Told what was typed, and for whom; answers with an error line to show, or `None` when
    /// it worked and the dialog closes.
    pub answer: Answer,
    /// Told when the person cancels.
    pub cancel: Rc<dyn Fn()>,
}

impl std::fmt::Debug for Ask {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ask") // text-check: not for people (debug output)
            .field("title", &self.title)
            .finish_non_exhaustive()
    }
}

/// The dialog and the polkit agent.
pub struct Permission {
    text: Rc<Text>,
    ui: RefCell<Ui>,
    window: gtk4::ApplicationWindow,
    ask: RefCell<Option<Ask>>,
    chosen: RefCell<usize>,
    error: RefCell<Option<String>>,
    busy: std::cell::Cell<bool>,
    /// The polkit request being answered: its cookie and the call to answer.
    polkit: RefCell<Option<(String, gio::DBusMethodInvocation)>>,
    pad: Rc<crate::unlock::Pad>,
}

impl std::fmt::Debug for Permission {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Permission") // text-check: not for people (debug output)
            .finish_non_exhaustive()
    }
}

impl Permission {
    /// The dialog, hidden until asked.
    pub fn new(app: &gtk4::Application, text: Rc<Text>, ui: Ui) -> Rc<Permission> {
        let window = gtk4::ApplicationWindow::builder()
            .application(app)
            .title(tr!(text, "shell-permission-title"))
            .decorated(false)
            .build();
        window.add_css_class("koreink");
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace(Some(NAMESPACE));
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            window.set_anchor(edge, true);
        }
        // Every key goes to the dialog while it is up.
        window.set_keyboard_mode(KeyboardMode::Exclusive);
        // Out of the way of the on-screen keyboard: the dialog fills the room the keyboard and
        // the top bar leave, so its password field and buttons are never under the keys.
        window.set_exclusive_zone(0);
        Rc::new(Permission {
            text,
            ui: RefCell::new(ui),
            window,
            ask: RefCell::new(None),
            chosen: RefCell::new(0),
            error: RefCell::new(None),
            busy: std::cell::Cell::new(false),
            polkit: RefCell::new(None),
            pad: crate::unlock::Pad::new(),
        })
    }

    /// New tokens after a change of theme or size.
    pub fn set_ui(&self, ui: Ui) {
        self.ui.replace(ui);
    }

    /// Show `ask`. A question already showing is cancelled first.
    pub fn ask(self: &Rc<Self>, ask: Ask) {
        if let Some(old) = self.ask.replace(None) {
            (old.cancel)();
        }
        let me = people::me();
        let at = ask.who.iter().position(|p| p.user == me).unwrap_or(0);
        self.chosen.replace(at);
        self.error.replace(None);
        self.busy.set(false);
        self.pad.clear();
        self.ask.replace(Some(ask));
        self.draw();
        self.window.present();
    }

    /// True while the dialog shows, so no screenshot is taken of it (docs/25).
    pub fn showing(&self) -> bool {
        self.window.is_visible()
    }

    /// Close the dialog.
    pub fn close(&self) {
        self.ask.replace(None);
        self.pad.clear();
        self.window.set_visible(false);
        self.window.set_child(None::<&gtk4::Widget>);
    }

    fn draw(self: &Rc<Self>) {
        let ui = self.ui.borrow().clone();
        let t = &self.text;
        let ask = self.ask.borrow();
        let Some(a) = ask.as_ref() else {
            return;
        };
        let gap = ui.tokens.gap as i32;
        let back = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        back.add_css_class("ki-sleep-page");
        let card = gtk4::Box::new(gtk4::Orientation::Vertical, gap * 2);
        card.add_css_class("ki-message");
        card.set_accessible_role(gtk4::AccessibleRole::AlertDialog);
        card.set_valign(gtk4::Align::Center);
        card.set_vexpand(true);
        card.set_margin_start(ui.tokens.margin as i32);
        card.set_margin_end(ui.tokens.margin as i32);
        let head = gtk4::Box::new(gtk4::Orientation::Horizontal, gap * 2);
        let lock = ui.icon("lock-key", 8.0);
        ui.decorative(&lock);
        head.append(&lock);
        let title = ui.heading(&a.title);
        title.set_css_classes(&["ki-message-title"]);
        title.set_wrap(true);
        title.set_xalign(0.0);
        head.append(&title);
        card.append(&head);
        card.append(&ui.paragraph(&a.words));
        let chosen = *self.chosen.borrow();
        if a.who.len() > 1 {
            let names: Vec<String> = a.who.iter().map(|p| p.name.clone()).collect();
            let list = gtk4::StringList::new(&names.iter().map(String::as_str).collect::<Vec<_>>());
            let drop = gtk4::DropDown::new(Some(list), None::<gtk4::Expression>);
            drop.add_css_class("ki-field");
            drop.set_selected(u32::try_from(chosen).unwrap_or(0));
            ui.named(&drop, &tr!(t, "shell-permission-who"));
            let me = Rc::clone(self);
            drop.connect_selected_notify(move |d| {
                me.chosen
                    .replace(usize::try_from(d.selected()).unwrap_or(0));
            });
            card.append(&drop);
        } else if let Some(p) = a.who.first() {
            let who = gtk4::Box::new(gtk4::Orientation::Horizontal, gap);
            who.add_css_class("ki-row");
            let i = ui.icon("user", 5.0);
            ui.decorative(&i);
            who.append(&i);
            who.append(&ui.text_label(&p.name));
            card.append(&who);
        }
        let cancel = ui.button(&tr!(t, "shell-library-cancel"), false);
        let me = Rc::clone(self);
        cancel.connect_clicked(move |_| me.cancelled());
        match a.secret {
            Secret::Password => {
                let field = ui.text_field(&tr!(t, "shell-password-title"), "");
                let entry = field.last_child().and_downcast::<gtk4::Entry>();
                if let Some(e) = &entry {
                    ui.password(e);
                }
                card.append(&field);
                if let Some(err) = self.error.borrow().as_ref() {
                    let l = ui.paragraph(err);
                    l.set_accessible_role(gtk4::AccessibleRole::Status);
                    card.append(&l);
                }
                let allow = ui.button(&a.button, true);
                allow.set_sensitive(!self.busy.get());
                let me = Rc::clone(self);
                let e2 = entry.clone();
                allow.connect_clicked(move |_| {
                    if let Some(e) = &e2 {
                        let typed = e.text().to_string();
                        e.set_text("");
                        if !typed.is_empty() {
                            me.send(typed);
                        }
                    }
                });
                if let Some(e) = &entry {
                    let a2 = allow.clone();
                    e.connect_activate(move |_| a2.emit_clicked());
                    e.grab_focus();
                }
                let row = gtk4::Box::new(gtk4::Orientation::Horizontal, gap * 2);
                row.set_homogeneous(true);
                row.append(&cancel);
                row.append(&allow);
                card.append(&row);
            }
            Secret::Pin => {
                if let Some(err) = self.error.borrow().as_ref() {
                    self.pad.say(err.clone());
                }
                let me = Rc::clone(self);
                let redraw: Rc<dyn Fn()> = Rc::new(move || me.draw());
                let me = Rc::clone(self);
                let open: Rc<dyn Fn(String)> = Rc::new(move |typed| me.send(typed));
                let me = Rc::clone(self);
                card.append(
                    &self.pad.page(
                        &ui,
                        crate::unlock::PadPage {
                            name: a
                                .who
                                .get(chosen)
                                .map(|p| p.name.clone())
                                .unwrap_or_default(),
                            why: None,
                            open_name: a.button.clone(),
                            open,
                            back: Some(Rc::new(move || me.cancelled())),
                            checking: self.busy.get(),
                            password_too: false,
                            redraw,
                            forgot: None,
                        },
                    ),
                );
            }
        }
        back.append(&card);
        self.window.set_child(Some(&back));
    }

    fn send(self: &Rc<Self>, typed: String) {
        let (answer, who) = {
            let ask = self.ask.borrow();
            let Some(a) = ask.as_ref() else { return };
            let Some(p) = a.who.get(*self.chosen.borrow()).cloned() else {
                return;
            };
            (a.answer.clone(), p)
        };
        self.busy.set(true);
        self.error.replace(None);
        self.draw();
        let me = Rc::clone(self);
        answer(
            &who,
            typed,
            Rc::new(move |error| {
                me.busy.set(false);
                match error {
                    None => me.close(),
                    Some(e) => {
                        me.error.replace(Some(e));
                        me.draw();
                    }
                }
            }),
        );
    }

    fn cancelled(&self) {
        if let Some(a) = self.ask.replace(None) {
            (a.cancel)();
        }
        self.close();
    }

    // ----- polkit -----

    /// Offer polkit this shell as the session's authentication agent. Without a system bus or
    /// polkit, nothing happens: changes to the device then cannot be made from the shell.
    pub fn start_agent(self: &Rc<Self>) {
        let me = Rc::clone(self);
        gio::bus_get(gio::BusType::System, gio::Cancellable::NONE, move |bus| {
            let Ok(bus) = bus else { return };
            let Ok(node) = gio::DBusNodeInfo::for_xml(AGENT_XML) else {
                return;
            };
            let Some(iface) =
                node.lookup_interface("org.freedesktop.PolicyKit1.AuthenticationAgent")
            else {
                return;
            };
            let me2 = Rc::clone(&me);
            let registered = bus
                .register_object(AGENT_PATH, &iface)
                .method_call(move |_, _, _, _, method, params, invocation| {
                    me2.polkit_call(method, &params, invocation);
                })
                .build();
            if registered.is_err() {
                return;
            }
            let language = me.text.language().to_string().replace('-', "_");
            let args = (subject(), language, AGENT_PATH).to_variant();
            bus.call(
                Some("org.freedesktop.PolicyKit1"),
                "/org/freedesktop/PolicyKit1/Authority",
                "org.freedesktop.PolicyKit1.Authority",
                "RegisterAuthenticationAgent",
                Some(&args),
                None,
                gio::DBusCallFlags::NONE,
                -1,
                gio::Cancellable::NONE,
                |r| {
                    if let Err(e) = r {
                        eprintln!("{e}"); // text-check: not for people (a log line from polkit)
                    }
                },
            );
        });
    }

    fn polkit_call(
        self: &Rc<Self>,
        method: &str,
        params: &glib::Variant,
        invocation: gio::DBusMethodInvocation,
    ) {
        match method {
            "BeginAuthentication" => {
                let parsed = params.get::<(
                    String,
                    String,
                    String,
                    std::collections::HashMap<String, String>,
                    String,
                    Vec<(String, glib::VariantDict)>,
                )>();
                let Some((_action, message, _icon, _details, cookie, identities)) = parsed else {
                    invocation.return_dbus_error(
                        "org.freedesktop.PolicyKit1.Error.Failed",
                        "bad arguments", // text-check: not for people (a D-Bus error)
                    );
                    return;
                };
                let uids: Vec<u32> = identities
                    .iter()
                    .filter(|(kind, _)| kind == "unix-user")
                    .filter_map(|(_, d)| d.lookup::<u32>("uid").ok().flatten())
                    .collect();
                let mut who: Vec<Person> = people::people()
                    .into_iter()
                    .filter(|p| uids.contains(&p.uid))
                    .collect();
                if who.is_empty() && uids.contains(&0) {
                    who.push(Person {
                        user: "root".into(),
                        name: tr!(self.text, "shell-permission-root"),
                        uid: 0,
                        admin: true,
                    });
                }
                if who.is_empty() {
                    invocation.return_dbus_error(
                        "org.freedesktop.PolicyKit1.Error.Failed",
                        "nobody can allow this here", // text-check: not for people (a D-Bus error)
                    );
                    return;
                }
                if let Some((_, old)) = self.polkit.replace(Some((cookie.clone(), invocation))) {
                    old.return_dbus_error(
                        "org.freedesktop.PolicyKit1.Error.Cancelled",
                        "replaced", // text-check: not for people (a D-Bus error)
                    );
                }
                let t = &self.text;
                let me = Rc::clone(self);
                let cookie2 = cookie.clone();
                let me2 = Rc::clone(self);
                self.ask(Ask {
                    title: message,
                    words: tr!(t, "shell-permission-words"),
                    who,
                    secret: Secret::Password,
                    button: tr!(t, "shell-permission-allow"),
                    answer: Rc::new(move |p, typed, done| {
                        me.run_helper(&p.user, &cookie2, typed, done);
                    }),
                    cancel: Rc::new(move || {
                        if let Some((_, inv)) = me2.polkit.replace(None) {
                            inv.return_dbus_error(
                                "org.freedesktop.PolicyKit1.Error.Cancelled",
                                "cancelled", // text-check: not for people (a D-Bus error)
                            );
                        }
                    }),
                });
            }
            "CancelAuthentication" => {
                let cookie = params.get::<(String,)>().map(|c| c.0).unwrap_or_default();
                let ours = self
                    .polkit
                    .borrow()
                    .as_ref()
                    .is_some_and(|(c, _)| *c == cookie);
                if ours {
                    if let Some((_, inv)) = self.polkit.replace(None) {
                        inv.return_dbus_error(
                            "org.freedesktop.PolicyKit1.Error.Cancelled",
                            "cancelled", // text-check: not for people (a D-Bus error)
                        );
                    }
                    self.ask.replace(None);
                    self.close();
                }
                invocation.return_value(None);
            }
            _ => invocation.return_dbus_error(
                "org.freedesktop.DBus.Error.UnknownMethod",
                "unknown method", // text-check: not for people (a D-Bus error)
            ),
        }
    }

    /// Give `password` to polkit's helper for `user` and `cookie`. The helper answers polkit
    /// itself; the dialog only learns whether it worked.
    fn run_helper(
        self: &Rc<Self>,
        user: &str,
        cookie: &str,
        password: String,
        done: Rc<dyn Fn(Option<String>)>,
    ) {
        let me = Rc::clone(self);
        let user = user.to_owned();
        let cookie = cookie.to_owned();
        glib::spawn_future_local(async move {
            let worked = helper_session(&user, &cookie, password).await;
            if worked {
                if let Some((_, inv)) = me.polkit.replace(None) {
                    inv.return_value(None);
                }
                done(None);
            } else {
                done(Some(tr!(me.text, "shell-permission-wrong")));
            }
        });
    }
}

/// This session, as polkit names a subject: the login session when there is one, otherwise
/// this process.
fn subject() -> (String, std::collections::HashMap<String, glib::Variant>) {
    let mut d = std::collections::HashMap::new();
    if let Ok(id) = std::env::var("XDG_SESSION_ID") {
        d.insert("session-id".to_owned(), id.to_variant());
        return ("unix-session".to_owned(), d);
    }
    let pid = std::process::id();
    let start = std::fs::read_to_string("/proc/self/stat") // text-check: not for people (a path)
        .ok()
        .and_then(|s| {
            // Field 22, after the name in parentheses.
            let after = s.rsplit_once(')')?.1;
            after.split_whitespace().nth(19)?.parse::<u64>().ok()
        })
        .unwrap_or(0);
    d.insert("pid".to_owned(), pid.to_variant());
    d.insert("start-time".to_owned(), start.to_variant());
    ("unix-process".to_owned(), d)
}

/// One conversation with polkit's helper: its socket where it runs, otherwise the program.
/// Lines from it are PAM prompts, then SUCCESS or FAILURE.
async fn helper_session(user: &str, cookie: &str, password: String) -> bool {
    let (input, output, _keep): (gio::InputStream, gio::OutputStream, Option<glib::Object>) =
        if std::path::Path::new(HELPER_SOCKET).exists() {
            let client = gio::SocketClient::new();
            let address = gio::UnixSocketAddress::new(std::path::Path::new(HELPER_SOCKET));
            let Ok(conn) = client.connect_future(&address).await else {
                return false;
            };
            let (i, o) = (conn.input_stream(), conn.output_stream());
            if o.write_all_future(format!("{user}\n").into_bytes(), glib::Priority::DEFAULT) // text-check: not for people (a protocol line)
                .await
                .is_err()
            {
                return false;
            }
            (i, o, Some(conn.upcast()))
        } else {
            let Ok(p) = gio::Subprocess::newv(
                &[std::ffi::OsStr::new(HELPER), std::ffi::OsStr::new(user)],
                gio::SubprocessFlags::STDIN_PIPE | gio::SubprocessFlags::STDOUT_PIPE,
            ) else {
                return false;
            };
            let (Some(i), Some(o)) = (p.stdout_pipe(), p.stdin_pipe()) else {
                return false;
            };
            (i, o, Some(p.upcast()))
        };
    let send = |line: String| {
        let o = output.clone();
        async move {
            o.write_all_future(line.into_bytes(), glib::Priority::DEFAULT)
                .await
                .is_ok()
        }
    };
    if !send(format!("{cookie}\n")).await {
        // text-check: not for people (a protocol line)
        return false;
    }
    let lines = gio::DataInputStream::new(&input);
    let mut answered = false;
    for _ in 0..16 {
        let Ok(line) = lines.read_line_utf8_future(glib::Priority::DEFAULT).await else {
            return false;
        };
        let Some(line) = line else { return false };
        let line = line.as_str().trim_end();
        if line.starts_with("SUCCESS") {
            return true;
        }
        if line.starts_with("FAILURE") {
            return false;
        }
        if line.starts_with("PAM_PROMPT_ECHO_OFF") && !answered {
            answered = true;
            if !send(format!("{password}\n")).await {
                // text-check: not for people (a protocol line)
                return false;
            }
        } else if line.starts_with("PAM_PROMPT_ECHO_OFF") || line.starts_with("PAM_PROMPT_ECHO_ON")
        {
            // A second question (a code, or the password again) cannot be answered here.
            return false;
        }
    }
    false
}
