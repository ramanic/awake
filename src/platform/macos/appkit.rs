//! SF Symbols and styled text, which tray-icon and muda do not offer directly on macOS.

use std::cell::RefCell;

use block2::RcBlock;
use objc2::AnyThread;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool};
use objc2_app_kit::{
    NSColor, NSFont, NSFontAttributeName, NSFontWeightMedium, NSFontWeightRegular,
    NSFontWeightSemibold, NSForegroundColorAttributeName, NSImage, NSImageSymbolConfiguration,
};
use objc2_foundation::{
    NSAttributedString, NSDictionary, NSMutableAttributedString, NSRect, NSString,
};
use tray_icon::NativeIcon;

thread_local! {
    // Keeps registered images alive; AppKit's named-image table does not own them.
    static IMAGES: RefCell<Vec<Retained<NSImage>>> = const { RefCell::new(Vec::new()) };
}

/// Point sizes that match the native menu bar and menu rows.
pub const BAR: f64 = 15.0;
pub const MENU: f64 = 13.0;

/// Registers an SF Symbol at the given size under a private image name and returns it as a
/// `NativeIcon`, so tray-icon and muda can load it with `imageNamed:`.
/// Tries each symbol in order and uses the first one this macOS version has.
pub fn symbol(names: &[&str], point_size: f64) -> Option<NativeIcon> {
    for name in names {
        let key = format!("awake.{name}.{point_size}");
        let ns_key = NSString::from_str(&key);
        if NSImage::imageNamed(&ns_key).is_some() {
            return Some(NativeIcon::from_name(key));
        }
        let Some(image) = NSImage::imageWithSystemSymbolName_accessibilityDescription(
            &NSString::from_str(name),
            None,
        ) else {
            continue;
        };
        // SAFETY: NSFontWeightMedium is a constant AppKit exports. Medium matches the stroke
        // weight of the system menu bar icons.
        let config =
            NSImageSymbolConfiguration::configurationWithPointSize_weight(point_size, unsafe {
                NSFontWeightMedium
            });
        let symbol = image.imageWithSymbolConfiguration(&config).unwrap_or(image);
        // Status bar buttons and menu rows clip a symbol image to its alignment rect, which for
        // many symbols leaves out parts such as the "zzz" of moon.zzz or the sun's top rays.
        // Drawing it into a plain image of the full size gives AppKit nothing to clip. The
        // handler runs at draw time, so the result stays sharp at every display scale.
        let size = symbol.size();
        let draw = RcBlock::new(move |rect: NSRect| {
            symbol.drawInRect(rect);
            Bool::YES
        });
        let image = NSImage::imageWithSize_flipped_drawingHandler(size, false, &draw);
        image.setTemplate(true);
        if image.setName(Some(&ns_key)) {
            IMAGES.with(|images| images.borrow_mut().push(image));
            return Some(NativeIcon::from_name(key));
        }
    }
    None
}

pub enum Style {
    Title,
    Subtitle,
    /// Menu bar countdown: system size with fixed-width digits so the title does not shift.
    Countdown,
}

/// Builds an attributed string from styled runs.
pub fn text(runs: &[(&str, Style)]) -> Retained<NSAttributedString> {
    let out = NSMutableAttributedString::new();
    for (s, style) in runs {
        // SAFETY: the weight constants are AppKit exports; the colours are dynamic system
        // colours, so the text follows light and dark mode.
        let (font, color) = unsafe {
            match style {
                Style::Title => (
                    NSFont::systemFontOfSize_weight(MENU, NSFontWeightSemibold),
                    Some(NSColor::labelColor()),
                ),
                Style::Subtitle => (
                    NSFont::systemFontOfSize(11.0),
                    Some(NSColor::secondaryLabelColor()),
                ),
                Style::Countdown => (
                    NSFont::monospacedDigitSystemFontOfSize_weight(
                        NSFont::menuBarFontOfSize(0.0).pointSize(),
                        NSFontWeightRegular,
                    ),
                    None,
                ),
            }
        };
        let mut keys: Vec<&NSString> = vec![unsafe { NSFontAttributeName }];
        let mut values: Vec<&AnyObject> = vec![&font];
        if let Some(color) = &color {
            keys.push(unsafe { NSForegroundColorAttributeName });
            values.push(color);
        }
        let attrs = NSDictionary::from_slices(&keys, &values);
        // SAFETY: every key is an attribute name and every value has the type that key expects.
        let run = unsafe {
            NSAttributedString::initWithString_attributes(
                NSAttributedString::alloc(),
                &NSString::from_str(s),
                Some(&attrs),
            )
        };
        out.appendAttributedString(&run);
    }
    Retained::into_super(out)
}
