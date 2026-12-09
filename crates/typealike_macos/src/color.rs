//! Colors that follow a switch between the light and the dark appearance while they show.

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_app_kit::{NSAppearance, NSColor};

/// A color that AppKit gets from `resolve` again for each appearance that draws it. Use it for a
/// color made from a system color with `colorWithAlphaComponent` or `blendedColorWithFraction`,
/// which keep only the appearance that is current when they run.
pub(crate) fn dynamic_color(
    resolve: impl Fn(&NSAppearance) -> Retained<NSColor> + 'static,
) -> Retained<NSColor> {
    let provider = RcBlock::new(move |appearance: NonNull<NSAppearance>| {
        // SAFETY: AppKit gives a valid appearance for the length of the call.
        let color = resolve(unsafe { appearance.as_ref() });
        NonNull::new(Retained::autorelease_ptr(color)).expect("a retained color is never null")
    });
    // SAFETY: the provider returns an autoreleased color, which lives until AppKit uses it.
    unsafe { NSColor::colorWithName_dynamicProvider(None, &provider) }
}

#[cfg(test)]
pub(crate) mod test_support {
    use std::cell::Cell;

    use block2::RcBlock;
    use objc2_app_kit::{
        NSAppearance, NSAppearanceName, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSColor, NSColorSpace,
    };
    use objc2_core_foundation::CGFloat;

    /// The red channel of `color` in sRGB, rounded, when AppKit draws it in the light and then in
    /// the dark appearance.
    pub(crate) fn rounded_reds_in_light_and_dark(color: &NSColor) -> [CGFloat; 2] {
        // SAFETY: the names are constants of AppKit.
        let names = unsafe { [NSAppearanceNameAqua, NSAppearanceNameDarkAqua] };
        names.map(|name| red_in(color, name).round())
    }

    fn red_in(color: &NSColor, name: &NSAppearanceName) -> CGFloat {
        let appearance = NSAppearance::appearanceNamed(name).expect("AppKit has the appearance");
        let red = Cell::new(CGFloat::NAN);
        appearance.performAsCurrentDrawingAppearance(&RcBlock::new(|| {
            let srgb = color
                .colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())
                .expect("the color converts to sRGB");
            red.set(srgb.redComponent());
        }));
        red.get()
    }
}
