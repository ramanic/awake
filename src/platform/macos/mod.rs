mod appkit;
pub mod dialog;
pub mod lid;
pub mod login;
pub mod power;

use std::path::PathBuf;

/// Where Awake keeps its lock and crash marker.
pub fn support_dir() -> PathBuf {
    let home = std::env::var_os("HOME").unwrap_or_default();
    PathBuf::from(home).join("Library/Application Support/Awake")
}

pub mod ui {
    use tao::event_loop::EventLoop;
    use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
    use tray_icon::menu::MenuItem;
    use tray_icon::menu::accelerator::{Accelerator, Code, Modifiers};
    use tray_icon::{NativeIcon, TrayIcon, TrayIconBuilder};

    use super::appkit::{self, Style};

    /// A menu bar app: no Dock icon and no app menu.
    pub fn prepare<T: 'static>(event_loop: &mut EventLoop<T>) {
        event_loop.set_activation_policy(ActivationPolicy::Accessory);
    }

    /// Menu bar icons: a sleeping moon when off, a sun when on.
    pub struct Icons([NativeIcon; 2]);

    impl Icons {
        pub fn new() -> Self {
            Self([
                appkit::symbol(&["moon.zzz", "moon"], appkit::BAR).expect("SF Symbol exists"),
                appkit::symbol(&["sun.max.fill", "sun.max"], appkit::BAR)
                    .expect("SF Symbol exists"),
            ])
        }

        pub fn builder(&self, builder: TrayIconBuilder) -> TrayIconBuilder {
            builder.with_native_icon(self.0[0].clone())
        }

        pub fn show(&self, tray: &TrayIcon, active: bool) {
            let _ = tray.set_native_icon(Some(self.0[usize::from(active)].clone()));
        }
    }

    pub fn menu_icon(names: &[&str]) -> Option<NativeIcon> {
        appkit::symbol(names, appkit::MENU)
    }

    /// Bold headline plus a grey detail line, like the status rows in Control Centre.
    pub fn set_status(item: &MenuItem, headline: &str, detail: &str) {
        item.set_attributed_title(Some(&appkit::text(&[
            (&format!("{headline}\n"), Style::Title),
            (detail, Style::Subtitle),
        ])));
    }

    pub fn set_header(item: &MenuItem, text: &str) {
        item.set_attributed_title(Some(&appkit::text(&[(text, Style::Subtitle)])));
    }

    /// Time left next to the icon, in fixed-width digits so the title does not shift.
    pub fn set_countdown(tray: &TrayIcon, text: Option<&str>) {
        match text {
            Some(t) => tray.set_attributed_title(Some(&appkit::text(&[(t, Style::Countdown)]))),
            None => tray.set_title(None::<&str>),
        }
    }

    pub fn quit_accelerator() -> Option<Accelerator> {
        Some(Accelerator::new(Modifiers::META, Code::KeyQ))
    }
}
