//! The app's icon in the Dock and in ⌘-Tab (decisions.md §2), set at launch so a development build,
//! a bare binary with no bundle, shows the flag instead of macOS's generic `exec`, and set again
//! when the Mac's appearance changes: bone in the light, night in the dark. A bundled build carries
//! the bone `AppIcon.icns` and shows it before launch too.

use gpui::WindowAppearance;
use objc2::{AllocAnyThread, MainThreadMarker};
use objc2_app_kit::{NSApplication, NSImage};
use objc2_foundation::NSData;

use crate::assets::{APP_ICON, APP_ICON_DARK};

/// The icon for the Mac's appearance.
fn icon(appearance: WindowAppearance) -> &'static [u8] {
    match appearance {
        WindowAppearance::Dark | WindowAppearance::VibrantDark => APP_ICON_DARK,
        WindowAppearance::Light | WindowAppearance::VibrantLight => APP_ICON,
    }
}

/// Sets the app's icon for the Mac's appearance, from the ones compiled in. On the main thread.
pub fn set(appearance: WindowAppearance) {
    let Some(main_thread) = MainThreadMarker::new() else { return };
    let data = NSData::with_bytes(icon(appearance));
    let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) else {
        // Compiled in and checked by a test: only a macOS that no longer reads icns gets here, and
        // then the Dock shows the generic icon, as before.
        eprintln!("oyez: macOS could not read the app icon");
        return;
    };
    // SAFETY: a valid image, set on the main thread as AppKit requires.
    unsafe { NSApplication::sharedApplication(main_thread).setApplicationIconImage(Some(&image)) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dark_appearances_get_the_night_flag_the_light_ones_the_bone() {
        for dark in [WindowAppearance::Dark, WindowAppearance::VibrantDark] {
            assert_eq!(icon(dark), APP_ICON_DARK, "{dark:?}");
        }
        for light in [WindowAppearance::Light, WindowAppearance::VibrantLight] {
            assert_eq!(icon(light), APP_ICON, "{light:?}");
        }
    }
}
