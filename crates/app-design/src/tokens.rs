//! Factory design tokens — single source of truth for the visual DS (light theme).
//!
//! DS values are expressed in px at a 14 px base font. [`rem`] converts them to the
//! window's relative unit (1 rem = [`BASE_FONT_SIZE`]), so the whole UI scales with the
//! app zoom (`theme.font_size`). `px` stays reserved for physical boundaries (hairlines,
//! window geometry) — documented exceptions only.
//!
//! Install once at startup with [`FxTokens::install`], then read with [`tokens`].
//! Screens never hardcode colors/sizes: they read `tokens(cx)` or `cx.theme()`.

use gpui_kit::component::Theme;
use gpui_kit::{px, rgb, AbsoluteLength, App, BoxShadow, FontWeight, Global, Hsla, Point, Rems};

/// Base font size: 1 rem = `14 px` at zoom 100 %.
pub const BASE_FONT_SIZE: f32 = 14.0;

/// Converts a DS value (`px` at base 14) into the window's relative unit:
/// `v px` at base 14 = `v / 14 rem`, so the whole UI scales with the app zoom.
#[must_use]
pub fn rem(v: f32) -> AbsoluteLength {
    AbsoluteLength::Rems(Rems(v / BASE_FONT_SIZE))
}

/// Opaque color from a 0xRRGGBB hex literal.
fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

/// Color from a 0xRRGGBB hex literal plus an alpha in 0.0-1.0.
fn ca(hex: u32, alpha: f32) -> Hsla {
    Hsla::from(rgb(hex)).alpha(alpha.clamp(0.0, 1.0))
}

/// A focus ring: a single spread-only accent shadow, no blur, no offset.
fn ring(ring_hex: u32) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: c(ring_hex),
        offset: Point::default(),
        blur_radius: px(0.0),
        spread_radius: px(2.0),
        inset: false,
    }]
}

/// A hairline ring shadow plus a soft drop shadow, from DS px values at base 14.
fn shadow(
    ring_hex: u32,
    dy: f32,
    blur: f32,
    spread: f32,
    rgb_hex: u32,
    alpha: f32,
) -> Vec<BoxShadow> {
    vec![
        BoxShadow {
            color: c(ring_hex),
            offset: Point::default(),
            blur_radius: px(0.0),
            spread_radius: px(1.0),
            inset: false,
        },
        BoxShadow {
            color: ca(rgb_hex, alpha),
            offset: Point::new(px(0.0), px(dy)),
            blur_radius: px(blur),
            spread_radius: px(spread),
            inset: false,
        },
    ]
}

/// One text style of the DS type scale.
#[derive(Clone, Copy, Debug)]
pub struct TextToken {
    pub size: AbsoluteLength,
    pub leading: AbsoluteLength,
    pub weight: FontWeight,
    pub tracking: f32,
}

/// One status color: dot (pastille), soft (fond), ink (texte lisible).
#[derive(Clone, Copy, Debug)]
pub struct StatusToken {
    pub dot: Hsla,
    pub soft: Hsla,
    pub ink: Hsla,
}

/// The Factory design tokens, installed as a global at startup.
#[derive(Clone, Debug)]
pub struct FxTokens {
    pub bg: Hsla,
    pub main: Hsla,
    pub card: Hsla,
    pub card_warm: Hsla,
    pub fill: Hsla,
    pub fill_strong: Hsla,
    pub fill_active: Hsla,
    pub fill_button: Hsla,
    pub fill_pressed: Hsla,
    pub avatar_human: Hsla,
    pub border_sidebar: Hsla,
    pub border: Hsla,
    pub border_card: Hsla,
    pub border_input: Hsla,
    pub border_subtle: Hsla,
    pub rail: Hsla,
    pub ink: Hsla,
    pub ink_2: Hsla,
    pub ink_3: Hsla,
    pub muted: Hsla,
    pub subtle: Hsla,
    pub faint: Hsla,
    pub accent: Hsla,
    pub on_accent: Hsla,
    pub link: Hsla,
    pub link_hover: Hsla,
    pub waiting: StatusToken,
    pub running: StatusToken,
    pub blocked: StatusToken,
    pub done: StatusToken,
    pub external: StatusToken,
    pub shadow_float: Vec<BoxShadow>,
    pub shadow_node: Vec<BoxShadow>,
    pub shadow_menu: Vec<BoxShadow>,
    pub shadow_panel: Vec<BoxShadow>,
    pub focus_ring: Vec<BoxShadow>,
    pub radius_xs: AbsoluteLength,
    pub radius_sm: AbsoluteLength,
    pub radius_avatar: AbsoluteLength,
    pub radius_md: AbsoluteLength,
    pub radius_input: AbsoluteLength,
    pub radius_lg: AbsoluteLength,
    pub radius_xl: AbsoluteLength,
    pub space_1: AbsoluteLength,
    pub space_2: AbsoluteLength,
    pub space_3: AbsoluteLength,
    pub space_4: AbsoluteLength,
    pub space_5: AbsoluteLength,
    pub space_6: AbsoluteLength,
    pub space_7: AbsoluteLength,
    pub space_8: AbsoluteLength,
    pub space_9: AbsoluteLength,
    pub h_chip: AbsoluteLength,
    pub h_filter: AbsoluteLength,
    pub h_control: AbsoluteLength,
    pub h_button: AbsoluteLength,
    pub h_input: AbsoluteLength,
    pub h_header: AbsoluteLength,
    pub w_sidebar: AbsoluteLength,
    pub w_sidebar_collapsed: AbsoluteLength,
    pub icon_nav: AbsoluteLength,
    pub icon_sm: AbsoluteLength,
    pub dot: AbsoluteLength,
    pub page_title: TextToken,
    pub title: TextToken,
    pub body: TextToken,
    pub body_strong: TextToken,
    pub small: TextToken,
    pub caption: TextToken,
    pub mono: TextToken,
    pub mono_small: TextToken,
}

impl FxTokens {
    /// The light theme (the DS only ships light for now; dark comes with the DS).
    #[must_use]
    pub fn light() -> Self {
        let text = |size: f32, leading: f32, weight: FontWeight, tracking: f32| TextToken {
            size: rem(size),
            leading: rem(leading),
            weight,
            tracking,
        };
        Self {
            bg: c(0xf3_f3_f1),
            main: c(0xfb_fb_fa),
            card: c(0xff_ff_ff),
            card_warm: c(0xfb_fa_f7),
            fill: c(0xf0_f0_ed),
            fill_strong: c(0xea_ea_e7),
            fill_active: c(0xe6_e6_e2),
            fill_button: c(0xed_ed_e9),
            fill_pressed: c(0xec_ec_e8),
            avatar_human: c(0xde_de_d9),
            border_sidebar: c(0xe8_e8_e4),
            border: c(0xe6_e6_e2),
            border_card: c(0xec_ec_e8),
            border_input: c(0xe3_e3_df),
            border_subtle: c(0xee_ee_eb),
            rail: c(0xd9_d9_d4),
            ink: c(0x1c_1c_1f),
            ink_2: c(0x2c_2c_31),
            ink_3: c(0x45_45_4c),
            muted: c(0x5e_5e_66),
            subtle: c(0x6a_6a_72),
            faint: c(0x8a_8a_92),
            accent: c(0x4f_4b_d8),
            on_accent: c(0xff_ff_ff),
            link: c(0x4b_49_c8),
            link_hover: c(0x33_31_8f),
            waiting: StatusToken {
                dot: c(0xe0_7b_2e),
                soft: c(0xfb_e9_da),
                ink: c(0xb4_57_0f),
            },
            running: StatusToken {
                dot: c(0x3b_6f_e0),
                soft: c(0xe8_ef_fd),
                ink: c(0x25_50_b8),
            },
            blocked: StatusToken {
                dot: c(0xd2_3f_3f),
                soft: c(0xfc_e8_e8),
                ink: c(0xa0_24_24),
            },
            done: StatusToken {
                dot: c(0x2f_9e_6a),
                soft: c(0xe6_f4_ec),
                ink: c(0x1c_6b_44),
            },
            external: StatusToken {
                dot: c(0xc9_8a_12),
                soft: c(0xfb_f5_e6),
                ink: c(0x6b_4a_00),
            },
            shadow_float: shadow(0xe6_e6_e2, 2.0, 10.0, 0.0, 0x14_14_1e, 0.04),
            shadow_node: shadow(0xe3_e3_df, 1.0, 3.0, 0.0, 0x14_14_1e, 0.05),
            shadow_menu: shadow(0xe6_e6_e2, 8.0, 24.0, 0.0, 0x14_14_1e, 0.10),
            shadow_panel: shadow(0xe6_e6_e2, 6.0, 20.0, 0.0, 0x14_14_1e, 0.08),
            focus_ring: ring(0x4f_4b_d8),
            radius_xs: rem(5.0),
            radius_sm: rem(6.0),
            radius_avatar: rem(7.0),
            radius_md: rem(8.0),
            radius_input: rem(10.0),
            radius_lg: rem(12.0),
            radius_xl: rem(14.0),
            space_1: rem(2.0),
            space_2: rem(4.0),
            space_3: rem(6.0),
            space_4: rem(8.0),
            space_5: rem(10.0),
            space_6: rem(12.0),
            space_7: rem(16.0),
            space_8: rem(20.0),
            space_9: rem(24.0),
            h_chip: rem(22.0),
            h_filter: rem(26.0),
            h_control: rem(28.0),
            h_button: rem(34.0),
            h_input: rem(36.0),
            h_header: rem(48.0),
            w_sidebar: rem(224.0),
            w_sidebar_collapsed: rem(56.0),
            icon_nav: rem(15.0),
            icon_sm: rem(13.0),
            dot: rem(8.0),
            page_title: text(22.0, 28.0, FontWeight::SEMIBOLD, -0.01),
            title: text(14.0, 20.0, FontWeight::SEMIBOLD, 0.0),
            body: text(13.0, 19.5, FontWeight::NORMAL, 0.0),
            body_strong: text(13.0, 19.5, FontWeight::SEMIBOLD, 0.0),
            small: text(12.0, 16.0, FontWeight::NORMAL, 0.0),
            caption: text(11.0, 14.0, FontWeight::MEDIUM, 0.0),
            mono: text(12.0, 18.0, FontWeight::NORMAL, 0.0),
            mono_small: text(11.0, 14.0, FontWeight::NORMAL, 0.0),
        }
    }

    /// Installs the tokens as a global and maps the gpui-kit base semantics onto them,
    /// so stock gpui-kit components (Button, Input, menus…) render in the Factory palette.
    pub fn install(self, cx: &mut App) {
        let t = self.clone();
        cx.set_global(self);
        Theme::update(cx, |theme| {
            theme.font_family = "Inter".into();
            theme.mono_font_family = "JetBrains Mono".into();
            theme.font_size = px(BASE_FONT_SIZE);
            theme.mono_font_size = px(12.0);
            theme.radius = px(8.0);
            theme.radius_lg = px(12.0);
            let colors = &mut theme.colors;
            colors.background = t.main;
            colors.foreground = t.ink;
            colors.sidebar = t.bg;
            colors.sidebar_foreground = t.ink_3;
            colors.sidebar_border = t.border_sidebar;
            colors.sidebar_accent = t.fill_active;
            colors.sidebar_accent_foreground = t.ink;
            colors.muted = t.fill;
            colors.muted_foreground = t.muted;
            colors.accent = t.fill;
            colors.accent_foreground = t.ink;
            colors.primary = t.accent;
            colors.primary_foreground = t.on_accent;
            colors.primary_hover = c(0x45_43_c9);
            colors.primary_active = c(0x3b_38_b3);
            colors.secondary = t.fill_button;
            colors.secondary_foreground = t.ink_2;
            colors.secondary_hover = t.fill_pressed;
            colors.secondary_active = t.fill_pressed;
            colors.border = t.border;
            colors.input = t.border_input;
            colors.ring = t.accent;
            colors.caret = t.ink;
            colors.popover = t.card;
            colors.popover_foreground = t.ink;
            colors.list = t.card;
            colors.list_hover = t.fill;
            colors.list_active = t.fill_active;
            colors.list_active_border = t.border;
            colors.button = t.fill_button;
            colors.button_foreground = t.ink_2;
            colors.button_hover = t.fill_pressed;
            colors.button_active = t.fill_active;
            colors.button_primary = t.accent;
            colors.button_primary_foreground = t.on_accent;
            colors.button_primary_hover = c(0x45_43_c9);
            colors.button_primary_active = c(0x3b_38_b3);
            colors.button_secondary = t.fill_button;
            colors.button_secondary_foreground = t.ink_2;
            colors.button_secondary_hover = t.fill_pressed;
            colors.button_secondary_active = t.fill_pressed;
            colors.danger = t.blocked.dot;
            colors.danger_foreground = t.on_accent;
            colors.success = t.done.dot;
            colors.success_foreground = t.on_accent;
            colors.warning = t.waiting.dot;
            colors.warning_foreground = t.on_accent;
            colors.info = t.running.dot;
            colors.info_foreground = t.on_accent;
            colors.link = t.link;
            colors.link_hover = t.link_hover;
            colors.link_active = t.link_hover;
        });
    }
}

impl Global for FxTokens {}

/// Reads the installed tokens.
pub fn tokens(cx: &App) -> &FxTokens {
    cx.global::<FxTokens>()
}
