mod appkit;
mod dialog;
mod duration;
mod lid;
mod login;
mod power;

use std::fs::{self, File};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration as StdDuration, Instant};

use chrono::{DateTime, Duration, Local};
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
use tray_icon::menu::accelerator::{Accelerator, Code, Modifiers};
use tray_icon::menu::{
    CheckMenuItem, IconMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu,
};
use tray_icon::{NativeIcon, TrayIcon, TrayIconBuilder};

use appkit::Style;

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
    indefinitely: IconMenuItem,
    timed: Submenu,
    presets: Vec<(MenuItem, Duration)>,
    custom: MenuItem,
    off: IconMenuItem,
    options: MenuItem,
    display: CheckMenuItem,
    lid: CheckMenuItem,
    login: CheckMenuItem,
    quit: MenuItem,
}

impl Items {
    fn new() -> Self {
        let icon = |names: &[&str]| appkit::symbol(names, appkit::MENU);
        let timed = Submenu::new("Stay awake for", true);
        timed.set_native_icon(icon(&["timer"]));
        let options = MenuItem::new("Options", false, None);
        options.set_attributed_title(Some(&appkit::text(&[("Options", Style::Subtitle)])));
        Self {
            // Enabled so the headline draws in full contrast; clicking it does nothing.
            status: MenuItem::new("Sleep allowed", true, None),
            indefinitely: IconMenuItem::with_native_icon(
                "Stay awake",
                true,
                icon(&["infinity"]),
                None,
            ),
            timed,
            presets: PRESETS
                .iter()
                .map(|&(label, mins)| (MenuItem::new(label, true, None), Duration::minutes(mins)))
                .collect(),
            custom: MenuItem::new("Custom…", true, None),
            off: IconMenuItem::with_native_icon("Let it sleep", false, icon(&["moon.zzz"]), None),
            options,
            display: CheckMenuItem::new("Keep display on", true, false, None),
            lid: CheckMenuItem::new("Stay awake with lid closed", true, false, None),
            login: CheckMenuItem::new("Start at login", true, login::is_enabled(), None),
            quit: MenuItem::new(
                "Quit Awake",
                true,
                Some(Accelerator::new(Modifiers::META, Code::KeyQ)),
            ),
        }
    }

    fn menu(&self) -> Menu {
        for (item, _) in &self.presets {
            self.timed.append(item).expect("menu item can be appended");
        }
        self.timed
            .append_items(&[&PredefinedMenuItem::separator(), &self.custom])
            .expect("menu items can be appended");

        let sep = PredefinedMenuItem::separator;
        Menu::with_items(&[
            &self.status,
            &sep(),
            &self.indefinitely,
            &self.timed,
            &self.off,
            &sep(),
            &self.options,
            &self.display,
            &self.lid,
            &sep(),
            &self.login,
            &self.quit,
        ])
        .expect("menu can be built")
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
    /// Menu bar icons for off and on.
    icons: [NativeIcon; 2],
    items: Items,
    session: Option<Session>,
    keep_display_on: bool,
    /// The user's choice. It only takes effect while a session is running.
    lid_mode: bool,
    lid_applied: bool,
    /// An admin prompt for the lid-closed permission is open.
    lid_prompt_open: bool,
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
        if let Some(deadline) = self.session.as_ref().map(|s| s.deadline) {
            // Take the new assertion before the old one drops so there is no gap.
            let kind = if on { Kind::Display } else { Kind::System };
            match Assertion::new(kind) {
                Ok(assertion) => {
                    self.session = Some(Session {
                        deadline,
                        _assertion: assertion,
                    })
                }
                Err(e) => {
                    dialog::alert(&format!("Could not change the display setting: {e}"));
                    self.refresh();
                    return;
                }
            }
        }
        self.keep_display_on = on;
        self.refresh();
    }

    fn set_lid_mode(&mut self, on: bool) {
        if on && !lid::is_permitted() {
            // Leave it unchecked until the admin prompt succeeds.
            self.items.lid.set_checked(false);
            if self.lid_prompt_open {
                return;
            }
            self.lid_prompt_open = true;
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

    fn lid_permission_done(&mut self, result: Result<(), String>) {
        self.lid_prompt_open = false;
        match result {
            // Checked again rather than going back through set_lid_mode, which would reopen
            // the prompt forever if sudo still refuses.
            Ok(()) if lid::is_permitted() => {
                self.lid_mode = true;
                self.sync_lid();
                self.refresh();
            }
            Ok(()) => dialog::alert(
                "The permission was installed, but sudo still asks for a password for pmset. \
                 Check that /etc/sudoers includes /private/etc/sudoers.d.",
            ),
            // An empty message or -128 means the user pressed Cancel.
            Err(e) if e.is_empty() || e.contains("-128") => {}
            Err(e) => dialog::alert(&format!("Lid-closed setup failed: {e}")),
        }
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

    /// Bold headline plus a grey detail line, like the status rows in Control Centre.
    fn status_text(&self) -> (String, String) {
        let (title, detail) = match self.session.as_ref().map(|s| s.deadline) {
            None => (
                "Sleep allowed",
                "Your Mac sleeps when it's idle".to_string(),
            ),
            Some(None) => ("Staying awake", "Until you turn it off".to_string()),
            Some(Some(d)) => (
                "Staying awake",
                format!(
                    "{}, until {}",
                    duration::long(d - Local::now()),
                    d.format("%H:%M")
                ),
            ),
        };
        let detail = match (self.lid_applied, self.session.is_some()) {
            (true, true) => format!("{detail}\nSafe to close the lid"),
            // Turning sleep back on failed; unticking lid-closed mode retries it.
            (true, false) => "Sleep is still disabled.\nUntick lid-closed mode to retry.".into(),
            _ => detail,
        };
        (title.to_string(), detail)
    }

    fn refresh(&mut self) {
        let active = self.session.is_some();
        self.items.off.set_enabled(active);
        self.items.display.set_checked(self.keep_display_on);
        self.items.lid.set_checked(self.lid_mode);
        if let Some(tray) = &self.tray {
            let _ = tray.set_native_icon(Some(self.icons[usize::from(active)].clone()));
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
            match &title {
                Some(t) => tray.set_attributed_title(Some(&appkit::text(&[(t, Style::Countdown)]))),
                None => tray.set_title(None::<&str>),
            }
        }
        // Keeps the "Xh Ym left" line in the menu in step with the title.
        let (headline, detail) = self.status_text();
        self.items.status.set_attributed_title(Some(&appkit::text(&[
            (&format!("{headline}\n"), Style::Title),
            (&detail, Style::Subtitle),
        ])));
        self.last_title = title;
    }

    fn ask_custom(&self) {
        let proxy = self.proxy.clone();
        thread::spawn(move || {
            let mut default = "1h".to_string();
            let prompt = "Stay awake for how long?\n\nExamples: 90 (minutes), 1h30m, or a time such as 18:30.";
            while let Some(input) = dialog::ask(prompt, &default) {
                match duration::parse_deadline(&input, Local::now()) {
                    Ok(deadline) => {
                        let _ = proxy.send_event(UserEvent::CustomDeadline(deadline));
                        return;
                    }
                    Err(e) => {
                        dialog::alert_and_wait(&e);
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

/// Where Awake keeps its lock and crash marker.
pub fn support_dir() -> PathBuf {
    let home = std::env::var_os("HOME").unwrap_or_default();
    PathBuf::from(home).join("Library/Application Support/Awake")
}

/// Holds an exclusive lock for the life of the process. A second copy, for example one opened
/// from Finder while the login item already runs, must not undo the first one's lid-closed mode.
fn single_instance_lock() -> Result<Option<File>, ()> {
    let dir = support_dir();
    let Ok(file) = fs::create_dir_all(&dir).and_then(|_| File::create(dir.join("awake.lock")))
    else {
        // Without a writable support folder there is nothing to lock; run anyway.
        return Ok(None);
    };
    file.try_lock().map(|_| Some(file)).map_err(|_| ())
}

fn main() {
    let Ok(_lock) = single_instance_lock() else {
        return;
    };
    lid::recover_after_crash();
    login::refresh_path();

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
        icons: [
            appkit::symbol(&["moon.zzz", "moon"], appkit::BAR).expect("SF Symbol exists"),
            appkit::symbol(&["sun.max.fill", "sun.max"], appkit::BAR).expect("SF Symbol exists"),
        ],
        items: Items::new(),
        session: None,
        keep_display_on: false,
        lid_mode: false,
        lid_applied: false,
        lid_prompt_open: false,
        last_title: None,
    };

    event_loop.run(move |event, _, control_flow| {
        match event {
            // macOS needs the tray icon to be created after the event loop starts.
            Event::NewEvents(StartCause::Init) => {
                app.tray = Some(
                    TrayIconBuilder::new()
                        .with_menu(Box::new(app.items.menu()))
                        .with_native_icon(app.icons[0].clone())
                        .with_tooltip("Awake")
                        .build()
                        .expect("tray icon can be created"),
                );
                app.refresh();
            }
            Event::UserEvent(UserEvent::Menu(e)) => app.handle_menu(e, control_flow),
            Event::UserEvent(UserEvent::CustomDeadline(d)) => app.start(Some(d)),
            Event::UserEvent(UserEvent::LidPermission(result)) => app.lid_permission_done(result),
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
