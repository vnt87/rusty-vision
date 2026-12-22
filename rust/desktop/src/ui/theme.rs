//! The original's looks: its surfaces, and the few shapes it repeats.

use std::{
    fs,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

use gpui_kit::component::button::*;
use gpui_kit::component::*;
use gpui_kit::*;
use rustyvision::{art, i18n};

pub const BG: u32 = 0x141414;
pub const PANEL: u32 = 0x1a1a1a;
pub const CARD: u32 = 0x1d1d1d;
pub const RAISED: u32 = 0x262626;
pub const ACTIVE: u32 = 0x2d2d2d;
pub const BORDER: u32 = 0x2a2a2a;
pub const BORDER_STRONG: u32 = 0x3d3d3d;
pub const TEXT: u32 = 0xf2f2f2;
pub const MUTED: u32 = 0x9a9a9a;
pub const FAINT: u32 = 0x5c5c5c;
pub const GREEN: u32 = 0x4ade80;
pub const RED: u32 = 0xf87171;

/// What can be chosen in Settings: the stored code and the name shown.
pub const CHOICES: [(&str, &str); 3] = [("system", "System"), ("light", "Light"), ("dark", "Dark")];

static LIGHT: AtomicBool = AtomicBool::new(false);

pub fn saved(folder: &Path) -> String {
    let stored = fs::read_to_string(folder.join("theme")).unwrap_or_default();
    CHOICES
        .iter()
        .map(|choice| choice.0)
        .find(|code| *code == stored.trim())
        .unwrap_or("dark")
        .to_owned()
}

pub fn save(folder: &Path, choice: &str) -> std::io::Result<()> {
    fs::create_dir_all(folder)?;
    fs::write(folder.join("theme"), choice)
}

/// A color of the dark palette, as it is in the theme in use.
pub fn rgb(color: u32) -> Rgba {
    let color = match color {
        _ if !LIGHT.load(Ordering::Relaxed) => color,
        BG | 0x161616 => 0xf6f6f6,
        PANEL | CARD => 0xffffff,
        RAISED => 0xf0f0f0,
        ACTIVE => 0xe6e6e6,
        BORDER => 0xe2e2e2,
        BORDER_STRONG => 0xcccccc,
        TEXT => 0x171717,
        MUTED => 0x666666,
        FAINT => 0xa3a3a3,
        GREEN => 0x15803d,
        RED => 0xdc2626,
        other => other,
    };
    gpui_kit::rgb(color)
}

pub fn apply(choice: &str, cx: &mut App) {
    let light = match choice {
        "light" => true,
        "system" => matches!(
            cx.window_appearance(),
            WindowAppearance::Light | WindowAppearance::VibrantLight
        ),
        _ => false,
    };
    LIGHT.store(light, Ordering::Relaxed);
    let mode = if light {
        ThemeMode::Light
    } else {
        ThemeMode::Dark
    };
    Theme::change(mode, None, cx);
    // The main button is the opposite of the page.
    let (strong, strong_hover, strong_active, on_strong) = if light {
        (0x171717, 0x333333, 0x444444, 0xffffff)
    } else {
        (0xffffff, 0xe6e6e6, 0xd0d0d0, 0x111111)
    };
    let theme = Theme::global_mut(cx);
    let colors = &mut theme.colors;
    colors.background = rgb(BG).into();
    colors.title_bar = rgb(BG).into();
    colors.title_bar_border = rgb(BORDER).into();
    colors.foreground = rgb(TEXT).into();
    colors.muted = rgb(RAISED).into();
    colors.muted_foreground = rgb(MUTED).into();
    colors.border = rgb(BORDER).into();
    colors.input = rgb(BORDER_STRONG).into();
    colors.popover = rgb(CARD).into();
    colors.primary = gpui_kit::rgb(strong).into();
    colors.primary_hover = gpui_kit::rgb(strong_hover).into();
    colors.primary_active = gpui_kit::rgb(strong_active).into();
    colors.primary_foreground = gpui_kit::rgb(on_strong).into();
    colors.secondary = rgb(RAISED).into();
    colors.secondary_hover = rgb(ACTIVE).into();
    colors.ring = rgb(FAINT).into();
    theme.radius = px(8.);
}

pub fn icon(name: &str) -> Icon {
    Icon::empty().path(format!("icons/{name}.svg"))
}

/// A provider's mark on a white tile, which keeps dark marks visible on any
/// theme. One without a mark shows its initial.
pub fn mark(id: &str, name: &str, size: f32) -> Div {
    let tile = div()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(size / 4.))
        .bg(gpui_kit::white());
    match rustyvision::art::provider(id) {
        Some(path) => tile.child(img(path).size(px(size * 0.66))),
        None => tile
            .text_size(px(size * 0.55))
            .font_bold()
            .text_color(gpui_kit::black())
            .child(
                name.chars()
                    .next()
                    .map(|c| c.to_uppercase().to_string())
                    .unwrap_or_default(),
            ),
    }
}

/// A rounded button with an icon and a label, as in the original's headers.
pub fn pill(id: impl Into<ElementId>, name: &str, label: impl Into<SharedString>) -> Button {
    Button::new(id)
        .icon(icon(name))
        .label(shared(label))
        .rounded(ButtonRounded::Size(px(16.)))
}

/// A square button that shows an icon only.
pub fn tool(id: impl Into<ElementId>, name: &str, tip: &'static str) -> Button {
    Button::new(id)
        .ghost()
        .icon(icon(name))
        .tooltip(i18n::t(tip))
}

/// A filter or option chip.
pub fn chip(id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .px_3()
        .py_1()
        .rounded_full()
        .text_sm()
        .cursor_pointer()
        .bg(rgb(if on { ACTIVE } else { PANEL }))
        .text_color(rgb(if on { TEXT } else { MUTED }))
        .hover(|style| style.bg(rgb(ACTIVE)))
        .child(shared(label))
}

/// The title row of a full page, with its buttons on the right.
pub fn header(title: &'static str, actions: impl IntoIterator<Item = AnyElement>) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .child(div().text_xl().font_bold().child(i18n::t(title)))
        .child(div().flex().gap_2().children(actions))
}

pub fn panel() -> Div {
    div()
        .bg(rgb(CARD))
        .border_1()
        .border_color(rgb(BORDER))
        .rounded(px(12.))
}

/// A banner of stills behind a centered title, as the original's hub pages open.
pub fn hero(stills: &[&str], title: &'static str, subtitle: &'static str) -> Div {
    let pictures = stills
        .iter()
        .filter_map(|name| art::still(name))
        .map(|path| {
            div()
                .flex_1()
                .h_full()
                .min_w_0()
                .overflow_hidden()
                .child(img(path).size_full().object_fit(ObjectFit::Cover))
        });
    div()
        .relative()
        .flex_none()
        .w_full()
        .min_h(px(250.))
        .rounded(px(12.))
        .overflow_hidden()
        .child(div().absolute().inset_0().flex().children(pictures))
        .child(div().absolute().inset_0().bg(rgba(0x141414a8)))
        .child(
            div()
                .relative()
                .text_color(gpui_kit::white())
                .min_h(px(250.))
                .v_flex()
                .items_center()
                .justify_center()
                .gap_3()
                .p_6()
                .child(div().text_3xl().font_bold().child(i18n::t(title)))
                .child(
                    div()
                        .max_w(px(520.))
                        .text_center()
                        .text_sm()
                        .child(i18n::t(subtitle)),
                ),
        )
}

/// A label in the chosen language, when the table knows it.
pub fn shared(label: impl Into<SharedString>) -> SharedString {
    let label = label.into();
    i18n::find(&label).map_or(label, SharedString::from)
}
