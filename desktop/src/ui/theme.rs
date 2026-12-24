//! Ender's colours (Woodland: daylight and after dark), the same as the settings page's
//! (server/ui.html), and how gpui-component's controls take them.

use gpui::{App, Hsla, px, rgba};
use gpui_component::{Theme, ThemeMode};

macro_rules! palette {
    ($($name:ident: $light:literal, $dark:literal;)*) => {
        #[derive(Clone, Copy, Debug)]
        pub struct Palette { $(pub $name: Hsla,)* }
        impl Palette {
            pub fn new(dark: bool) -> Self {
                Palette { $($name: rgba(if dark { $dark } else { $light }).into(),)* }
            }
        }
    };
}

palette! {
    bg: 0xFAF3E5FF, 0x171F20FF;
    side: 0xF3EAD9FF, 0x131A1BFF;
    panel: 0xFFFCF4FF, 0x24302FFF;
    ink: 0x362A23FF, 0xF5EDDFFF;
    muted: 0x827563FF, 0xADB5A7FF;
    faint: 0x82756380, 0xADB5A780;
    line: 0xEDE3D1FF, 0x2E3B39FF;
    fill: 0x8275631A, 0xADB5A724;
    tint: 0xF6E3D6FF, 0xEF917924;
    accent: 0xBB4639FF, 0xEF9179FF;
    dot: 0xC94B3CFF, 0xEF9179FF;
    link: 0x536448FF, 0xC4D9ACFF;
    button: 0x536448FF, 0xB5CBA1FF;
    button_hover: 0x5B6E4FFF, 0xC7DFB1FF;
    button_ink: 0xFFF9EDFF, 0x192B25FF;
    qr_bg: 0xFFFCF4FF, 0xE8E0D0FF;
    toggle: 0x536448FF, 0x8FB083FF;
    ok: 0x748759FF, 0xB1D4A0FF;
    video: 0x7F3930FF, 0xF2BAA7FF;
    jar: 0xF0E4CFFF, 0x202E31FF;
    jar_rim: 0xFFFCF4FF, 0x304744FF;
    jar_edge: 0xEADFCBFF, 0x304744FF;
    liquid: 0xBB4639FF, 0x8A4A47FF;
    liquid_top: 0xD46A51FF, 0xBD7563FF;
    on_liquid: 0xFFF8ECFF, 0xFFF3DFFF;
    stem: 0x788A5FFF, 0xA7C99AFF;
    leaf: 0x87996CFF, 0x789A80FF;
    mushroom_stem: 0xFFF8E9FF, 0xD8EED1FF;
    mushroom_edge: 0xE2D1B5FF, 0x88B4A1FF;
    cap: 0xBB4639FF, 0x87B6A4FF;
    spot: 0xFFF3DBFF, 0xE9FFD7FF;
    warn: 0xB7792BFF, 0xE3B56BFF;
    danger: 0xB3261EFF, 0xFF6B5EFF;
}

/// The colours in use.
pub fn palette(cx: &App) -> Palette {
    Palette::new(Theme::global(cx).is_dark())
}

pub fn apply(dark: bool, cx: &mut App) {
    Theme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, None, cx);
    let p = Palette::new(dark);
    Theme::update(cx, |theme| {
        theme.radius = px(7.);
        theme.font_size = px(15.); // the controls' text is 7/8 of it: 13 px, like the rest
        let c = &mut theme.colors;
        c.background = p.panel;
        c.foreground = p.ink;
        c.muted = p.fill;
        c.muted_foreground = p.muted;
        c.border = p.line;
        c.input = p.line;
        c.ring = p.accent;
        c.caret = p.ink;
        c.selection = p.accent.opacity(0.3);
        c.popover = p.panel;
        c.popover_foreground = p.ink;
        c.accent = p.fill;
        c.accent_foreground = p.ink;
        c.list = p.panel;
        c.list_hover = p.fill;
        c.list_active = p.tint;
        c.list_active_border = p.accent;
        c.primary = p.button;
        c.primary_hover = p.button_hover;
        c.primary_active = p.button_hover;
        c.primary_foreground = p.button_ink;
        c.button_primary = p.button;
        c.button_primary_hover = p.button_hover;
        c.button_primary_active = p.button_hover;
        c.button_primary_foreground = p.button_ink;
        c.button = p.panel;
        c.button_hover = p.fill;
        c.button_active = p.fill;
        c.button_foreground = p.ink;
        c.switch = p.faint;
        c.switch_thumb = gpui::white();
        c.scrollbar_thumb = p.faint;
        c.scrollbar_thumb_hover = p.muted;
        c.danger = p.danger;
    });
}
