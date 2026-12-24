//! Shared theme tokens for Sonarium.
//!
//! The theme registry (`sonarium-themes`) stores one JSON file per palette with
//! light `vars` and a `dark` override map. This crate parses those files into a
//! typed, renderer-agnostic [`Theme`] so Android (Compose) and the gpui desktop
//! read the exact same tokens and colours instead of duplicating Tailwind/CSS.

use std::collections::BTreeMap;
use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// A theme file as stored in `sonarium-themes/v2/themes/*.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ThemeFile {
    pub version: u32,
    pub name: String,
    pub author: String,
    pub description: String,
    pub tags: Vec<String>,
    pub palette: [String; 4],
    #[serde(default)]
    pub vars: BTreeMap<String, String>,
    #[serde(default)]
    pub dark: Option<BTreeMap<String, String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    Light,
    Dark,
}

/// A straight-alpha sRGB colour, channels in `0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    pub fn from_rgba8(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: a as f32 / 255.0,
        }
    }

    pub fn to_rgba8(self) -> [u8; 4] {
        [
            channel_to_u8(self.r),
            channel_to_u8(self.g),
            channel_to_u8(self.b),
            channel_to_u8(self.a),
        ]
    }

    /// `0xRRGGBBAA`, convenient for gpui's `rgba(u32)`.
    pub fn to_rgba_u32(self) -> u32 {
        let [r, g, b, a] = self.to_rgba8();
        u32::from_be_bytes([r, g, b, a])
    }

    /// `#rrggbb` for opaque colours, `#rrggbbaa` otherwise.
    pub fn to_hex(self) -> String {
        let [r, g, b, a] = self.to_rgba8();
        if a == 255 {
            format!("#{r:02x}{g:02x}{b:02x}")
        } else {
            format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
        }
    }

    pub fn with_alpha(self, alpha: f32) -> Self {
        Self {
            a: alpha.clamp(0.0, 1.0),
            ..self
        }
    }

    /// Mix two colours in sRGB, matching the fallback used when a theme omits a
    /// derived token such as `primary-text`.
    pub fn mix_srgb(self, other: Self, amount: f32) -> Self {
        let amount = amount.clamp(0.0, 1.0);
        let lerp = |a: f32, b: f32| a + (b - a) * amount;
        Self {
            r: lerp(self.r, other.r),
            g: lerp(self.g, other.g),
            b: lerp(self.b, other.b),
            a: lerp(self.a, other.a),
        }
    }
}

fn channel_to_u8(channel: f32) -> u8 {
    (channel.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ThemeColors {
    pub background: Color,
    pub foreground: Color,
    pub muted: Color,
    pub muted_foreground: Color,
    pub card: Color,
    pub card_foreground: Color,
    pub popover: Color,
    pub popover_foreground: Color,
    pub input: Color,
    pub input_foreground: Color,
    pub primary: Color,
    pub primary_foreground: Color,
    pub primary_text: Color,
    pub border: Color,
    pub ring: Color,
    pub overlay: Color,
    pub accent_green: Color,
    pub accent_yellow: Color,
    pub accent_purple: Color,
    pub accent_blue: Color,
    pub accent_orange: Color,
    pub accent_cyan: Color,
    pub accent_red: Color,
    pub accent_green_foreground: Color,
    pub accent_yellow_foreground: Color,
    pub accent_purple_foreground: Color,
    pub accent_blue_foreground: Color,
    pub accent_orange_foreground: Color,
    pub accent_cyan_foreground: Color,
    pub accent_red_foreground: Color,
    pub topbar: Color,
    pub topbar_foreground: Color,
    pub bottombar: Color,
    pub bottombar_foreground: Color,
    pub sidebar_left: Color,
    pub sidebar_left_foreground: Color,
    pub sidebar_right: Color,
    pub sidebar_right_foreground: Color,
    pub seekbar: Color,
    pub seekbar_foreground: Color,
    pub seekbar_track: Color,
    pub seekbar_track_foreground: Color,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ThemeRadii {
    pub sm: f32,
    pub md: f32,
    pub lg: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ThemeTypography {
    pub font_family: String,
    pub font_family_heading: String,
    pub font_family_mono: String,
    pub font_weight_normal: u32,
    pub font_weight_bold: u32,
    pub font_weight_extra_bold: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ThemeShadow {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub color: Color,
}

/// Resolved palette for one mode, independent of CSS or platform UI toolkits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Theme {
    pub schema_version: u32,
    pub name: String,
    pub author: String,
    pub description: String,
    pub tags: Vec<String>,
    pub palette: [String; 4],
    pub mode: ThemeMode,
    pub colors: ThemeColors,
    pub radii: ThemeRadii,
    pub typography: ThemeTypography,
    pub shadow: ThemeShadow,
    pub border_width: f32,
}

#[derive(Debug, Error, PartialEq)]
pub enum ThemeError {
    #[error("unsupported theme version {0}; expected 2")]
    UnsupportedVersion(u32),
    #[error("theme JSON is invalid: {0}")]
    Json(String),
    #[error("theme is missing required token `{0}`")]
    MissingToken(String),
    #[error("theme token `{key}` has an invalid value `{value}`: {reason}")]
    InvalidToken {
        key: String,
        value: String,
        reason: String,
    },
}

impl ThemeFile {
    pub const VERSION: u32 = 2;

    pub fn parse(json: &str) -> Result<Self, ThemeError> {
        let theme: Self =
            serde_json::from_str(json).map_err(|error| ThemeError::Json(error.to_string()))?;
        if theme.version != Self::VERSION {
            return Err(ThemeError::UnsupportedVersion(theme.version));
        }
        Ok(theme)
    }

    pub fn load(path: &Path) -> Result<Self, ThemeError> {
        let json =
            std::fs::read_to_string(path).map_err(|error| ThemeError::Json(error.to_string()))?;
        Self::parse(&json)
    }

    /// Resolve the theme for `mode`. Dark uses the `dark` override map, or the
    /// light `vars` when a theme does not define a separate dark palette.
    pub fn resolve(&self, mode: ThemeMode) -> Result<Theme, ThemeError> {
        if self.version != Self::VERSION {
            return Err(ThemeError::UnsupportedVersion(self.version));
        }
        let overrides = match mode {
            ThemeMode::Light => None,
            ThemeMode::Dark => self.dark.as_ref(),
        };
        let vars = ResolvedVars {
            base: &self.vars,
            overrides,
        };

        let background = vars.required_color("background")?;
        let foreground = vars.required_color("foreground")?;
        let muted = vars.required_color("muted")?;
        let muted_foreground = vars.required_color("muted-foreground")?;
        let card = vars.required_color("card")?;
        let card_foreground = vars.required_color("card-foreground")?;
        let popover = vars.required_color("popover")?;
        let popover_foreground = vars.required_color("popover-foreground")?;
        let input = vars.required_color("input")?;
        let input_foreground = vars.required_color("input-foreground")?;
        let primary = vars.required_color("primary")?;
        let primary_foreground = vars.required_color("primary-foreground")?;
        let border = vars.required_color("border")?;
        let ring = vars.required_color("ring")?;
        let overlay = vars.required_color("overlay")?;

        let accent_green = vars.required_color("accent-green")?;
        let accent_yellow = vars.required_color("accent-yellow")?;
        let accent_purple = vars.required_color("accent-purple")?;
        let accent_blue = vars.required_color("accent-blue")?;
        let accent_orange = vars.required_color("accent-orange")?;
        let accent_cyan = vars.required_color("accent-cyan")?;
        let accent_red = vars.required_color("accent-red")?;

        let colors = ThemeColors {
            background,
            foreground,
            muted,
            muted_foreground,
            card,
            card_foreground,
            popover,
            popover_foreground,
            input,
            input_foreground,
            primary,
            primary_foreground,
            primary_text: vars.color_or("primary-text", primary.mix_srgb(foreground, 0.4))?,
            border,
            ring,
            overlay,
            accent_green,
            accent_yellow,
            accent_purple,
            accent_blue,
            accent_orange,
            accent_cyan,
            accent_red,
            accent_green_foreground: vars.color_or("accent-green-foreground", background)?,
            accent_yellow_foreground: vars.color_or("accent-yellow-foreground", background)?,
            accent_purple_foreground: vars.color_or("accent-purple-foreground", background)?,
            accent_blue_foreground: vars.color_or("accent-blue-foreground", background)?,
            accent_orange_foreground: vars.color_or("accent-orange-foreground", background)?,
            accent_cyan_foreground: vars.color_or("accent-cyan-foreground", background)?,
            accent_red_foreground: vars.color_or("accent-red-foreground", primary_foreground)?,
            topbar: vars.color_or("topbar", card)?,
            topbar_foreground: vars.color_or("topbar-foreground", muted_foreground)?,
            bottombar: vars.color_or("bottombar", input)?,
            bottombar_foreground: vars.color_or("bottombar-foreground", foreground)?,
            sidebar_left: vars.color_or("sidebar-left", card)?,
            sidebar_left_foreground: vars.color_or("sidebar-left-foreground", muted_foreground)?,
            sidebar_right: vars.color_or("sidebar-right", background)?,
            sidebar_right_foreground: vars.color_or("sidebar-right-foreground", foreground)?,
            seekbar: vars.color_or("seekbar", primary)?,
            seekbar_foreground: vars.color_or("seekbar-foreground", primary_foreground)?,
            seekbar_track: vars.color_or("seekbar-track", muted)?,
            seekbar_track_foreground: vars
                .color_or("seekbar-track-foreground", muted_foreground)?,
        };

        let default_radius = 0.0;
        let radii = ThemeRadii {
            sm: vars.px_or("radius-sm", default_radius)?,
            md: vars.px_or("radius-md", default_radius)?,
            lg: vars.px_or("radius-lg", default_radius)?,
        };

        let typography = ThemeTypography {
            font_family: vars.text_or("font-family", "system-ui, sans-serif"),
            font_family_heading: vars.text_or("font-family-heading", "system-ui, sans-serif"),
            font_family_mono: vars.text_or("font-family-mono", "ui-monospace, monospace"),
            font_weight_normal: vars.weight_or("font-weight-normal", 400)?,
            font_weight_bold: vars.weight_or("font-weight-bold", 700)?,
            font_weight_extra_bold: vars.weight_or("font-weight-extra-bold", 800)?,
        };

        let shadow = ThemeShadow {
            x: vars.px_or("shadow-x", 0.0)?,
            y: vars.px_or("shadow-y", 0.0)?,
            blur: vars.px_or("shadow-blur", 0.0)?,
            color: vars.color_or("shadow-color", Color::new(0.0, 0.0, 0.0, 1.0))?,
        };

        Ok(Theme {
            schema_version: 1,
            name: self.name.clone(),
            author: self.author.clone(),
            description: self.description.clone(),
            tags: self.tags.clone(),
            palette: self.palette.clone(),
            mode,
            colors,
            radii,
            typography,
            shadow,
            border_width: vars.px_or("border-width", 1.0)?,
        })
    }
}

impl Theme {
    pub fn to_json(&self) -> Result<String, ThemeError> {
        serde_json::to_string(self).map_err(|error| ThemeError::Json(error.to_string()))
    }

    pub fn from_json(json: &str) -> Result<Self, ThemeError> {
        serde_json::from_str(json).map_err(|error| ThemeError::Json(error.to_string()))
    }

    /// First concrete font family from a CSS-ish font stack, e.g.
    /// `'DM Sans', system-ui, sans-serif` -> `DM Sans`.
    pub fn primary_font_family(stack: &str) -> &str {
        stack
            .split(',')
            .next()
            .map(str::trim)
            .unwrap_or(stack)
            .trim_matches(['\'', '"'])
    }

    pub fn sans_family(&self) -> &str {
        Self::primary_font_family(&self.typography.font_family)
    }

    pub fn heading_family(&self) -> &str {
        Self::primary_font_family(&self.typography.font_family_heading)
    }

    pub fn mono_family(&self) -> &str {
        Self::primary_font_family(&self.typography.font_family_mono)
    }
}

struct ResolvedVars<'a> {
    base: &'a BTreeMap<String, String>,
    overrides: Option<&'a BTreeMap<String, String>>,
}

impl<'a> ResolvedVars<'a> {
    fn raw(&self, key: &str) -> Option<&'a str> {
        self.overrides
            .and_then(|map| map.get(key))
            .or_else(|| self.base.get(key))
            .map(String::as_str)
    }

    fn text_or(&self, key: &str, fallback: &str) -> String {
        self.raw(key)
            .map(str::trim)
            .filter(|value| !value.is_empty() && *value != "none")
            .unwrap_or(fallback)
            .to_string()
    }

    fn color_or(&self, key: &str, fallback: Color) -> Result<Color, ThemeError> {
        match self.raw(key) {
            Some(value) => parse_color(value).map_err(|reason| ThemeError::InvalidToken {
                key: key.to_string(),
                value: value.to_string(),
                reason,
            }),
            None => Ok(fallback),
        }
    }

    fn required_color(&self, key: &str) -> Result<Color, ThemeError> {
        let value = self
            .raw(key)
            .ok_or_else(|| ThemeError::MissingToken(key.to_string()))?;
        parse_color(value).map_err(|reason| ThemeError::InvalidToken {
            key: key.to_string(),
            value: value.to_string(),
            reason,
        })
    }

    fn px_or(&self, key: &str, fallback: f32) -> Result<f32, ThemeError> {
        match self.raw(key) {
            Some(value) => parse_px(value).map_err(|reason| ThemeError::InvalidToken {
                key: key.to_string(),
                value: value.to_string(),
                reason,
            }),
            None => Ok(fallback),
        }
    }

    fn weight_or(&self, key: &str, fallback: u32) -> Result<u32, ThemeError> {
        match self.raw(key) {
            Some(value) => value
                .trim()
                .parse::<u32>()
                .map_err(|_| ThemeError::InvalidToken {
                    key: key.to_string(),
                    value: value.to_string(),
                    reason: "expected a numeric font weight".to_string(),
                }),
            None => Ok(fallback),
        }
    }
}

fn parse_px(value: &str) -> Result<f32, String> {
    let trimmed = value.trim();
    let number = trimmed
        .strip_suffix("px")
        .or_else(|| trimmed.strip_suffix("rem"))
        .unwrap_or(trimmed)
        .trim();
    let parsed = number
        .parse::<f32>()
        .map_err(|_| "expected a pixel value".to_string())?;
    if !parsed.is_finite() || parsed < 0.0 {
        return Err("pixel values must be finite and non-negative".to_string());
    }
    Ok(parsed)
}

/// Parse a CSS colour subset used by theme files: hex and `oklch()`.
pub fn parse_color(value: &str) -> Result<Color, String> {
    let trimmed = value.trim();
    if let Some(hex) = trimmed.strip_prefix('#') {
        return parse_hex(hex);
    }
    let lower = trimmed.to_ascii_lowercase();
    if let Some(body) = lower
        .strip_prefix("oklch(")
        .and_then(|s| s.strip_suffix(')'))
    {
        return parse_oklch(body);
    }
    if lower == "transparent" {
        return Ok(Color::new(0.0, 0.0, 0.0, 0.0));
    }
    if lower == "white" {
        return Ok(Color::new(1.0, 1.0, 1.0, 1.0));
    }
    if lower == "black" {
        return Ok(Color::new(0.0, 0.0, 0.0, 1.0));
    }
    Err("expected hex, oklch(), white, black or transparent".to_string())
}

fn parse_hex(hex: &str) -> Result<Color, String> {
    let digits: Vec<u8> = hex
        .chars()
        .map(|c| c.to_digit(16).map(|n| n as u8))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| "hex colour contains a non-hex digit".to_string())?;
    match digits.len() {
        3 => Ok(Color::from_rgba8(
            digits[0] * 17,
            digits[1] * 17,
            digits[2] * 17,
            255,
        )),
        4 => Ok(Color::from_rgba8(
            digits[0] * 17,
            digits[1] * 17,
            digits[2] * 17,
            digits[3] * 17,
        )),
        6 => Ok(Color::from_rgba8(
            digits[0] * 16 + digits[1],
            digits[2] * 16 + digits[3],
            digits[4] * 16 + digits[5],
            255,
        )),
        8 => Ok(Color::from_rgba8(
            digits[0] * 16 + digits[1],
            digits[2] * 16 + digits[3],
            digits[4] * 16 + digits[5],
            digits[6] * 16 + digits[7],
        )),
        _ => Err("hex colour must be 3, 4, 6 or 8 digits".to_string()),
    }
}

fn parse_oklch(body: &str) -> Result<Color, String> {
    let (color_part, alpha_part) = match body.split_once('/') {
        Some((left, right)) => (left.trim(), Some(right.trim())),
        None => (body.trim(), None),
    };
    let mut parts = color_part.split_whitespace();
    let l_raw = parts
        .next()
        .ok_or_else(|| "oklch() is missing lightness".to_string())?;
    let c_raw = parts
        .next()
        .ok_or_else(|| "oklch() is missing chroma".to_string())?;
    let h_raw = parts
        .next()
        .ok_or_else(|| "oklch() is missing hue".to_string())?;
    if parts.next().is_some() {
        return Err("oklch() has too many arguments".to_string());
    }

    let lightness = parse_unit_number(l_raw, true)?;
    let chroma = parse_unit_number(c_raw, false)?;
    let hue = parse_angle(h_raw)?;
    let alpha = match alpha_part {
        Some(raw) => parse_alpha(raw)?,
        None => 1.0,
    };

    let radians = hue.to_radians();
    let a = chroma * radians.cos();
    let b = chroma * radians.sin();

    let l_ = lightness + 0.396_337_78 * a + 0.215_803_76 * b;
    let m_ = lightness - 0.105_561_35 * a - 0.063_854_17 * b;
    let s_ = lightness - 0.089_484_78 * a - 1.291_485_55 * b;

    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;

    let r_lin = 4.076_741_66 * l - 3.307_711_59 * m + 0.230_969_93 * s;
    let g_lin = -1.268_438_00 * l + 2.609_757_40 * m - 0.341_319_39 * s;
    let b_lin = -0.004_196_08 * l - 0.703_418_61 * m + 1.707_614_70 * s;

    Ok(Color::new(
        linear_to_srgb(r_lin),
        linear_to_srgb(g_lin),
        linear_to_srgb(b_lin),
        alpha,
    ))
}

fn parse_unit_number(raw: &str, is_lightness: bool) -> Result<f32, String> {
    if let Some(percent) = raw.strip_suffix('%') {
        let value = percent
            .parse::<f32>()
            .map_err(|_| format!("invalid percentage `{raw}`"))?;
        return if is_lightness {
            Ok(value / 100.0)
        } else {
            Ok(value * 0.004)
        };
    }
    raw.parse::<f32>()
        .map_err(|_| format!("invalid number `{raw}`"))
}

fn parse_angle(raw: &str) -> Result<f32, String> {
    let trimmed = raw.trim();
    if let Some(deg) = trimmed.strip_suffix("deg") {
        deg.parse::<f32>()
            .map_err(|_| format!("invalid angle `{raw}`"))
    } else if let Some(turn) = trimmed.strip_suffix("turn") {
        turn.parse::<f32>()
            .map(|value| value * 360.0)
            .map_err(|_| format!("invalid angle `{raw}`"))
    } else if let Some(rad) = trimmed.strip_suffix("rad") {
        rad.parse::<f32>()
            .map(|value| value.to_degrees())
            .map_err(|_| format!("invalid angle `{raw}`"))
    } else {
        trimmed
            .parse::<f32>()
            .map_err(|_| format!("invalid angle `{raw}`"))
    }
}

fn parse_alpha(raw: &str) -> Result<f32, String> {
    let alpha = if let Some(percent) = raw.strip_suffix('%') {
        percent
            .parse::<f32>()
            .map_err(|_| format!("invalid alpha `{raw}`"))?
            / 100.0
    } else {
        raw.parse::<f32>()
            .map_err(|_| format!("invalid alpha `{raw}`"))?
    };
    Ok(alpha.clamp(0.0, 1.0))
}

fn linear_to_srgb(channel: f32) -> f32 {
    let channel = channel.clamp(0.0, 1.0);
    if channel <= 0.003_130_8 {
        12.92 * channel
    } else {
        1.055 * channel.powf(1.0 / 2.4) - 0.055
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_json() -> &'static str {
        r##"{
      "version": 2,
      "name": "Termina Night",
      "author": "sonarium",
      "description": "Dark navy with muted teal and violet.",
      "tags": ["sonarium", "dark"],
      "palette": ["#0b1220", "#7de3ff", "#a78bfa", "#e8eef7"],
      "vars": {
        "background": "#0b1220",
        "foreground": "#e8eef7",
        "muted": "#131c2e",
        "muted-foreground": "#9fb0c7",
        "card": "#131c2e",
        "card-foreground": "#e8eef7",
        "popover": "#182238",
        "popover-foreground": "#e8eef7",
        "input": "#10182a",
        "input-foreground": "#e8eef7",
        "primary": "#7de3ff",
        "primary-foreground": "#0b1220",
        "accent-green": "#43d9a3",
        "accent-yellow": "#ffd166",
        "accent-purple": "#a78bfa",
        "accent-blue": "#7aa2ff",
        "accent-orange": "#ff9d5c",
        "accent-cyan": "#7de3ff",
        "accent-red": "#c0122f",
        "accent-green-foreground": "#0b1220",
        "accent-yellow-foreground": "#0b1220",
        "accent-purple-foreground": "#0b1220",
        "accent-blue-foreground": "#0b1220",
        "accent-orange-foreground": "#0b1220",
        "accent-cyan-foreground": "#0b1220",
        "accent-red-foreground": "#ffffff",
        "border": "#24314d",
        "border-width": "1px",
        "ring": "#7de3ff",
        "overlay": "#04070ea6",
        "shadow-color": "#000000",
        "shadow-x": "0px",
        "shadow-y": "4px",
        "shadow-blur": "12px",
        "font-family": "'DM Sans', system-ui, sans-serif",
        "font-family-heading": "'Bricolage Grotesque', sans-serif",
        "font-family-mono": "'Space Mono', monospace",
        "font-weight-normal": "400",
        "font-weight-bold": "700",
        "font-weight-extra-bold": "800",
        "radius-sm": "4px",
        "radius-md": "8px",
        "radius-lg": "12px",
        "seekbar-track": "oklch(0.1700 0.0376 263.41)"
      },
      "dark": {
        "accent-purple": "#b45cdd"
      }
    }"##
    }

    #[test]
    fn parses_hex_and_oklch_colors() {
        assert_eq!(
            parse_color("#0b1220").unwrap().to_rgba8(),
            [11, 18, 32, 255]
        );
        assert_eq!(parse_color("#000").unwrap().to_rgba8(), [0, 0, 0, 255]);
        assert_eq!(
            parse_color("#04070ea6").unwrap().to_rgba8(),
            [4, 7, 14, 166]
        );
        assert_eq!(parse_color("#0b1220").unwrap().to_hex(), "#0b1220");
        assert_eq!(
            parse_color("oklch(0% 0 0)").unwrap().to_rgba8(),
            [0, 0, 0, 255]
        );
        assert_eq!(
            parse_color("oklch(100% 0 0)").unwrap().to_rgba8(),
            [255, 255, 255, 255]
        );
        let red = parse_color("oklch(0.627955 0.257683 29.2339)")
            .unwrap()
            .to_rgba8();
        assert!((red[0] as i16 - 255).abs() <= 2, "{red:?}");
        assert!(red[1] <= 2, "{red:?}");
        assert!(red[2] <= 2, "{red:?}");
        let alpha = parse_color("oklch(0% 0 0 / 0.4)").unwrap().to_rgba8();
        assert_eq!(alpha[3], 102);
        assert!(parse_color("color-mix(in oklab, red, blue)").is_err());
        assert!(parse_color("#12").is_err());
    }

    #[test]
    fn resolves_light_and_dark_palettes() {
        let file = ThemeFile::parse(sample_json()).unwrap();
        let light = file.resolve(ThemeMode::Light).unwrap();
        assert_eq!(light.colors.background.to_hex(), "#0b1220");
        assert_eq!(light.colors.accent_purple.to_hex(), "#a78bfa");
        assert_eq!(light.colors.overlay.to_rgba8(), [4, 7, 14, 166]);
        assert_eq!(light.radii.md, 8.0);
        assert_eq!(light.border_width, 1.0);
        assert_eq!(light.typography.font_weight_bold, 700);
        assert_eq!(light.shadow.blur, 12.0);
        assert_eq!(light.sans_family(), "DM Sans");
        assert_eq!(light.heading_family(), "Bricolage Grotesque");
        assert_eq!(light.mono_family(), "Space Mono");
        assert_eq!(light.colors.seekbar, light.colors.primary);

        let dark = file.resolve(ThemeMode::Dark).unwrap();
        assert_eq!(dark.colors.accent_purple.to_hex(), "#b45cdd");
        assert_eq!(dark.colors.background, light.colors.background);
        assert_eq!(dark.mode, ThemeMode::Dark);
    }

    #[test]
    fn falls_back_to_light_vars_when_dark_is_missing() {
        let mut value: serde_json::Value = serde_json::from_str(sample_json()).unwrap();
        value.as_object_mut().unwrap().remove("dark");
        let file: ThemeFile = serde_json::from_value(value).unwrap();
        let light = file.resolve(ThemeMode::Light).unwrap();
        let dark = file.resolve(ThemeMode::Dark).unwrap();
        assert_eq!(light.colors, dark.colors);
        assert_eq!(dark.mode, ThemeMode::Dark);
    }

    #[test]
    fn dark_overrides_inherit_from_vars() {
        let file = ThemeFile::parse(sample_json()).unwrap();
        let dark = file.resolve(ThemeMode::Dark).unwrap();
        assert_eq!(dark.colors.seekbar_track.to_hex() != "#000000", true);
        assert_eq!(
            dark.typography.font_family,
            "'DM Sans', system-ui, sans-serif"
        );
    }

    #[test]
    fn reports_missing_and_invalid_tokens() {
        let mut value: serde_json::Value = serde_json::from_str(sample_json()).unwrap();
        value["vars"].as_object_mut().unwrap().remove("background");
        let file: ThemeFile = serde_json::from_value(value).unwrap();
        assert_eq!(
            file.resolve(ThemeMode::Light),
            Err(ThemeError::MissingToken("background".into()))
        );

        let mut value: serde_json::Value = serde_json::from_str(sample_json()).unwrap();
        value["vars"]["border"] = serde_json::json!("var(--something)");
        let file: ThemeFile = serde_json::from_value(value).unwrap();
        assert!(matches!(
            file.resolve(ThemeMode::Light),
            Err(ThemeError::InvalidToken { .. })
        ));
    }

    #[test]
    fn rejects_unknown_version_and_fields() {
        let mut value: serde_json::Value = serde_json::from_str(sample_json()).unwrap();
        value["version"] = serde_json::json!(1);
        assert!(matches!(
            serde_json::from_value::<ThemeFile>(value)
                .map_err(|error| ThemeError::Json(error.to_string()))
                .and_then(|file| file.resolve(ThemeMode::Light)),
            Err(ThemeError::Json(_)) | Err(ThemeError::UnsupportedVersion(1))
        ));

        let mut value: serde_json::Value = serde_json::from_str(sample_json()).unwrap();
        value["extra"] = serde_json::json!(true);
        assert!(ThemeFile::parse(&value.to_string()).is_err());
    }

    #[test]
    fn round_trips_resolved_theme_json() {
        let file = ThemeFile::parse(sample_json()).unwrap();
        let theme = file.resolve(ThemeMode::Dark).unwrap();
        let json = theme.to_json().unwrap();
        let parsed = Theme::from_json(&json).unwrap();
        assert_eq!(theme, parsed);
        assert!(json.contains("\"accent_purple\""));
    }

    #[test]
    fn exposes_a_json_schema_for_resolved_tokens() {
        let schema = serde_json::to_value(schemars::schema_for!(Theme)).unwrap();
        let text = schema.to_string();
        assert!(text.contains("ThemeColors"));
        assert!(text.contains("accent_purple"));
    }
}
