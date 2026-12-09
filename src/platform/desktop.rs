//! Parts Linux and Windows share: drawn tray icons, plain-text menu rows and dialogs.

pub mod ui {
    use tao::event_loop::EventLoop;
    use tray_icon::menu::MenuItem;
    use tray_icon::menu::accelerator::Accelerator;
    use tray_icon::{Icon, NativeIcon, TrayIcon, TrayIconBuilder};

    use super::icons;

    pub fn prepare<T: 'static>(_event_loop: &mut EventLoop<T>) {}

    /// Tray icons: a slate moon when off, an amber sun when on. Coloured rather than
    /// monochrome so they read on both light and dark panels.
    pub struct Icons([Icon; 2]);

    impl Icons {
        pub fn new() -> Self {
            Self([icons::moon(), icons::sun()])
        }

        pub fn builder(&self, builder: TrayIconBuilder) -> TrayIconBuilder {
            builder.with_icon(self.0[0].clone())
        }

        pub fn show(&self, tray: &TrayIcon, active: bool) {
            let _ = tray.set_icon(Some(self.0[usize::from(active)].clone()));
        }
    }

    pub fn menu_icon(_names: &[&str]) -> Option<NativeIcon> {
        None
    }

    /// Tray menus here cannot style text or wrap lines, so the status fits on one line.
    pub fn set_status(item: &MenuItem, headline: &str, detail: &str) {
        item.set_text(format!("{headline}: {}", detail.replace('\n', ", ")));
    }

    pub fn set_header(item: &MenuItem, text: &str) {
        item.set_text(text);
    }

    /// Linux panels show the title next to the icon; Windows shows only the tooltip.
    pub fn set_countdown(tray: &TrayIcon, text: Option<&str>) {
        tray.set_title(text);
        let tooltip = match text {
            Some(t) => format!("Awake: {t} left"),
            None => "Awake".to_string(),
        };
        let _ = tray.set_tooltip(Some(tooltip));
    }

    pub fn quit_accelerator() -> Option<Accelerator> {
        None
    }
}

pub mod dialog {
    use tinyfiledialogs::MessageBoxIcon;

    // Some tinyfiledialogs backends (zenity, PowerShell) reject straight quotes in text.
    fn clean(s: &str) -> String {
        s.replace('"', "\u{201C}").replace('\'', "\u{2019}")
    }

    /// Shows a warning without blocking the caller, so the menu and timers keep running.
    pub fn alert(message: &str) {
        let message = message.to_string();
        std::thread::spawn(move || alert_and_wait(&message));
    }

    /// Shows a warning and returns when the user closes it.
    pub fn alert_and_wait(message: &str) {
        tinyfiledialogs::message_box_ok("Awake", &clean(message), MessageBoxIcon::Warning);
    }

    /// Asks for text. Returns `None` when the user cancels.
    pub fn ask(prompt: &str, default: &str) -> Option<String> {
        tinyfiledialogs::input_box("Awake", &clean(prompt), default)
    }
}

/// Anti-aliased sun and moon drawn in code, so no image files or icon fonts are needed.
mod icons {
    use tray_icon::Icon;

    const SIZE: u32 = 64;
    const SAMPLES: u32 = 4;
    const SUN: [u8; 3] = [0xF5, 0xA6, 0x23];
    const MOON: [u8; 3] = [0x7D, 0x8A, 0x9E];

    pub fn sun() -> Icon {
        draw(SUN, |x, y| {
            let (dx, dy) = (x - 32.0, y - 32.0);
            let r = (dx * dx + dy * dy).sqrt();
            if r <= 12.0 {
                return true;
            }
            // Eight rays: short capsules between radius 18 and 27.
            (0..8).any(|i| {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                let (ux, uy) = (a.cos(), a.sin());
                let along = (dx * ux + dy * uy).clamp(18.0, 27.0);
                let (px, py) = (dx - ux * along, dy - uy * along);
                (px * px + py * py).sqrt() <= 2.8
            })
        })
    }

    pub fn moon() -> Icon {
        draw(MOON, |x, y| {
            let inside = |cx: f32, cy: f32, r: f32| (x - cx).powi(2) + (y - cy).powi(2) <= r * r;
            inside(30.0, 34.0, 22.0) && !inside(42.0, 24.0, 19.0)
        })
    }

    fn draw(rgb: [u8; 3], covered: impl Fn(f32, f32) -> bool) -> Icon {
        let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
        for py in 0..SIZE {
            for px in 0..SIZE {
                let mut hits = 0;
                for sy in 0..SAMPLES {
                    for sx in 0..SAMPLES {
                        let x = px as f32 + (sx as f32 + 0.5) / SAMPLES as f32;
                        let y = py as f32 + (sy as f32 + 0.5) / SAMPLES as f32;
                        hits += u32::from(covered(x, y));
                    }
                }
                let alpha = (hits * 255 / (SAMPLES * SAMPLES)) as u8;
                rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], alpha]);
            }
        }
        Icon::from_rgba(rgba, SIZE, SIZE).expect("icon buffer has the right size")
    }
}
