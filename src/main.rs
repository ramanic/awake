mod dialog;
mod duration;
mod icon;
mod lid;
mod login;
mod power;

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration as StdDuration, Instant};

use chrono::{DateTime, Duration, Local};
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{TrayIcon, TrayIconBuilder};

use power::{Assertion, Kind};

const PRESETS: [(&str, i64); 6] = [
    ("15 minutes", 15),
    ("30 minutes", 30),
    ("1 hour", 60),
    ("2 hours", 120),
    ("4 hours", 240),
    ("8 hours", 480),
];

enum UserEvent {
    Menu(MenuEvent),
    CustomDeadline(DateTime<Local>),
    LidPermission(Result<(), String>),
    Quit,
}

struct Items {
    status: MenuItem,
    indefinitely: MenuItem,
    presets: Vec<(MenuItem, Duration)>,
    custom: MenuItem,
    off: MenuItem,
    display: CheckMenuItem,
    lid: CheckMenuItem,
    login: CheckMenuItem,
    quit: MenuItem,
}

impl Items {
    fn new() -> Self {
        Self {
            status: MenuItem::new("Awake: off", false, None),
            indefinitely: MenuItem::new("Keep awake indefinitely", true, None),
            presets: PRESETS
                .iter()
                .map(|&(label, mins)| {
                    (
                        MenuItem::new(format!("Keep awake for {label}"), true, None),
                        Duration::minutes(mins),
                    )
                })
                .collect(),
            custom: MenuItem::new("Keep awake for…", true, None),
            off: MenuItem::new("Turn off", false, None),
            display: CheckMenuItem::new("Keep display on", true, false, None),
            lid: CheckMenuItem::new("Keep awake with lid closed", true, false, None),
            login: CheckMenuItem::new("Start at login", true, login::is_enabled(), None),
            quit: MenuItem::new("Quit Awake", true, None),
        }
    }

    fn menu(&self) -> Menu {
        let sep = PredefinedMenuItem::separator;
        let menu = Menu::with_items(&[&self.status, &sep(), &self.indefinitely])
            .expect("menu can be built");
        for (item, _) in &self.presets {
            menu.append(item).expect("menu item can be appended");
        }
        menu.append_items(&[
            &self.custom,
            &self.off,
            &sep(),
            &self.display,
            &self.lid,
            &sep(),
            &self.login,
            &self.quit,
        ])
        .expect("menu items can be appended");
        menu
    }
}

struct Session {
    /// `None` means indefinitely.
    deadline: Option<DateTime<Local>>,
    _assertion: Assertion,
}

struct App {
    proxy: EventLoopProxy<UserEvent>,
    tray: Option<TrayIcon>,
    items: Items,
    session: Option<Session>,
    keep_display_on: bool,
    /// The user's choice. It only takes effect while a session is running.
    lid_mode: bool,
    lid_applied: bool,
    last_title: Option<String>,
}

impl App {
    fn start(&mut self, deadline: Option<DateTime<Local>>) {
        let kind = if self.keep_display_on {
            Kind::Display
        } else {
            Kind::System
        };
        match Assertion::new(kind) {
            Ok(assertion) => {
                self.session = Some(Session {
                    deadline,
                    _assertion: assertion,
                })
            }
            Err(e) => dialog::alert(&format!("Could not keep the Mac awake: {e}")),
        }
        self.sync_lid();
        self.refresh();
    }

    fn stop(&mut self) {
        self.session = None;
        self.sync_lid();
        self.refresh();
    }

    fn set_keep_display_on(&mut self, on: bool) {
        self.keep_display_on = on;
        if let Some(deadline) = self.session.as_ref().map(|s| s.deadline) {
            // Take the new assertion before the old one drops so there is no gap.
            let kind = if on { Kind::Display } else { Kind::System };
            if let Ok(assertion) = Assertion::new(kind) {
                self.session = Some(Session {
                    deadline,
                    _assertion: assertion,
                });
            }
        }
        self.refresh();
    }

    fn set_lid_mode(&mut self, on: bool) {
        if on && !lid::is_permitted() {
            // Leave it unchecked until the admin prompt succeeds.
            self.items.lid.set_checked(false);
            let proxy = self.proxy.clone();
            thread::spawn(move || {
                let _ = proxy.send_event(UserEvent::LidPermission(lid::install_permission()));
            });
            return;
        }
        self.lid_mode = on;
        self.sync_lid();
        self.refresh();
    }

    fn sync_lid(&mut self) {
        let want = self.lid_mode && self.session.is_some();
        if want == self.lid_applied {
            return;
        }
        match lid::set_sleep_disabled(want) {
            Ok(()) => self.lid_applied = want,
            Err(e) => {
                dialog::alert(&e);
                if want {
                    self.lid_mode = false;
                }
            }
        }
    }

    /// Ends the session when its timer runs out and keeps the countdown current.
    fn tick(&mut self) {
        let expired = self
            .session
            .as_ref()
            .and_then(|s| s.deadline)
            .is_some_and(|d| d <= Local::now());
        if expired {
            self.stop();
            dialog::notify("Awake", "Timer finished. Your Mac can sleep again.");
        } else {
            self.refresh_title(false);
        }
    }

    fn status_text(&self) -> String {
        let status = match self.session.as_ref().map(|s| s.deadline) {
            None => return "Awake: off".into(),
            Some(None) => "Awake: on indefinitely".to_string(),
            Some(Some(d)) => format!(
                "Awake: {}, until {}",
                duration::long(d - Local::now()),
                d.format("%H:%M")
            ),
        };
        if self.lid_applied {
            format!("{status}, lid closed OK")
        } else {
            status
        }
    }

    fn refresh(&mut self) {
        let active = self.session.is_some();
        self.items.off.set_enabled(active);
        self.items.display.set_checked(self.keep_display_on);
        self.items.lid.set_checked(self.lid_mode);
        if let Some(tray) = &self.tray {
            let _ = tray.set_icon_templated(Some(icon::make(active)));
        }
        self.refresh_title(true);
    }

    fn refresh_title(&mut self, force: bool) {
        let title = self
            .session
            .as_ref()
            .and_then(|s| s.deadline)
            .map(|d| duration::short(d - Local::now()));
        if !force && title == self.last_title {
            return;
        }
        if let Some(tray) = &self.tray {
            tray.set_title(title.as_deref());
        }
        // Keeps the "Xh Ym left" line in the menu in step with the title.
        self.items.status.set_text(self.status_text());
        self.last_title = title;
    }

    fn ask_custom(&self) {
        let proxy = self.proxy.clone();
        thread::spawn(move || {
            let mut default = "1h".to_string();
            let prompt = "Keep awake for how long?\n\nExamples: 90 (minutes), 1h30m, or a time such as 18:30.";
            while let Some(input) = dialog::ask(prompt, &default) {
                match duration::parse_deadline(&input, Local::now()) {
                    Ok(deadline) => {
                        let _ = proxy.send_event(UserEvent::CustomDeadline(deadline));
                        return;
                    }
                    Err(e) => {
                        dialog::alert(&e);
                        default = input;
                    }
                }
            }
        });
    }

    fn handle_menu(&mut self, event: MenuEvent, control_flow: &mut ControlFlow) {
        let id = event.id;
        let items = &self.items;
        if id == *items.indefinitely.id() {
            self.start(None);
        } else if let Some(&(_, span)) = items.presets.iter().find(|(item, _)| *item.id() == id) {
            self.start(Some(Local::now() + span));
        } else if id == *items.custom.id() {
            self.ask_custom();
        } else if id == *items.off.id() {
            self.stop();
        } else if id == *items.display.id() {
            let on = items.display.is_checked();
            self.set_keep_display_on(on);
        } else if id == *items.lid.id() {
            let on = items.lid.is_checked();
            self.set_lid_mode(on);
        } else if id == *items.login.id() {
            let on = items.login.is_checked();
            if let Err(e) = login::set_enabled(on) {
                dialog::alert(&format!("Could not change the login item: {e}"));
            }
            self.items.login.set_checked(login::is_enabled());
        } else if id == *items.quit.id() {
            self.quit(control_flow);
        }
    }

    fn quit(&mut self, control_flow: &mut ControlFlow) {
        self.stop();
        *control_flow = ControlFlow::Exit;
    }
}

fn main() {
    lid::recover_after_crash();

    let mut event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    event_loop.set_activation_policy(ActivationPolicy::Accessory);

    // The menu callback runs on another thread; the Mutex makes the proxy Sync.
    let menu_proxy = Mutex::new(event_loop.create_proxy());
    MenuEvent::set_event_handler(Some(Arc::new(move |event| {
        let _ = menu_proxy
            .lock()
            .unwrap()
            .send_event(UserEvent::Menu(event));
    })));

    // Turn lid-closed mode off on Ctrl+C, `kill` or `launchctl stop`.
    let signal_proxy = Mutex::new(event_loop.create_proxy());
    ctrlc::set_handler(move || {
        let _ = signal_proxy.lock().unwrap().send_event(UserEvent::Quit);
    })
    .expect("signal handler can be installed");

    let mut app = App {
        proxy: event_loop.create_proxy(),
        tray: None,
        items: Items::new(),
        session: None,
        keep_display_on: false,
        lid_mode: false,
        lid_applied: false,
        last_title: None,
    };

    event_loop.run(move |event, _, control_flow| {
        match event {
            // macOS needs the tray icon to be created after the event loop starts.
            Event::NewEvents(StartCause::Init) => {
                app.tray = Some(
                    TrayIconBuilder::new()
                        .with_menu(Box::new(app.items.menu()))
                        .with_icon_templated(icon::make(false))
                        .with_tooltip("Awake")
                        .build()
                        .expect("tray icon can be created"),
                );
                app.refresh();
            }
            Event::UserEvent(UserEvent::Menu(e)) => app.handle_menu(e, control_flow),
            Event::UserEvent(UserEvent::CustomDeadline(d)) => app.start(Some(d)),
            Event::UserEvent(UserEvent::LidPermission(result)) => match result {
                Ok(()) => app.set_lid_mode(true),
                // An empty message or -128 means the user pressed Cancel.
                Err(e) if e.is_empty() || e.contains("-128") => {}
                Err(e) => dialog::alert(&format!("Lid-closed setup failed: {e}")),
            },
            Event::UserEvent(UserEvent::Quit) => app.quit(control_flow),
            Event::LoopDestroyed => app.stop(),
            _ => {}
        }

        if *control_flow != ControlFlow::Exit {
            app.tick();
            let timed = app.session.as_ref().is_some_and(|s| s.deadline.is_some());
            *control_flow = if timed {
                ControlFlow::WaitUntil(Instant::now() + StdDuration::from_secs(1))
            } else {
                ControlFlow::Wait
            };
        }
    });
}
