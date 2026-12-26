//! Colours, and the palette made from the accent of Windows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

pub const fn rgb(hex: u32) -> Color {
    Color { r: ((hex >> 16) & 255) as f32 / 255.0, g: ((hex >> 8) & 255) as f32 / 255.0, b: (hex & 255) as f32 / 255.0, a: 1.0 }
}

impl Color {
    pub const WHITE: Color = rgb(0xffffff);
    pub const BLACK: Color = rgb(0);
    pub const fn alpha(self, a: f32) -> Color {
        Color { a, ..self }
    }
    pub fn mix(self, o: Color, t: f32) -> Color {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Color { r: m(self.r, o.r), g: m(self.g, o.g), b: m(self.b, o.b), a: m(self.a, o.a) }
    }
    pub fn luminance(self) -> f32 {
        let f = |c: f32| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
        0.2126 * f(self.r) + 0.7152 * f(self.g) + 0.0722 * f(self.b)
    }
    pub fn contrast(self, o: Color) -> f32 {
        let (a, b) = (self.luminance(), o.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
    pub fn hsl(self) -> (f32, f32, f32) {
        let (mx, mn) = (self.r.max(self.g).max(self.b), self.r.min(self.g).min(self.b));
        let (l, d) = ((mx + mn) / 2.0, mx - mn);
        if d < 1e-5 {
            return (0.0, 0.0, l);
        }
        let s = d / (1.0 - (2.0 * l - 1.0).abs()).max(1e-5);
        let h = if mx == self.r {
            ((self.g - self.b) / d).rem_euclid(6.0)
        } else if mx == self.g {
            (self.b - self.r) / d + 2.0
        } else {
            (self.r - self.g) / d + 4.0
        };
        (h * 60.0, s.min(1.0), l)
    }
    pub fn from_hsl(h: f32, s: f32, l: f32) -> Color {
        let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
        let hp = h.rem_euclid(360.0) / 60.0;
        let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
        let (r, g, b) = match hp as u32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        let m = l - c / 2.0;
        Color { r: r + m, g: g + m, b: b + m, a: 1.0 }
    }
    pub fn hex(self) -> String {
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("#{:02x}{:02x}{:02x}", q(self.r), q(self.g), q(self.b))
    }
    pub fn parse(s: &str) -> Option<Color> {
        let h = s.trim().trim_start_matches('#');
        (h.len() == 6).then(|| u32::from_str_radix(h, 16).ok()).flatten().map(rgb)
    }
}

/// Same hue, in the range where it works as an accent on dark and light glass.
pub fn vivid(c: Color) -> Color {
    let (h, s, l) = c.hsl();
    readable(Color::from_hsl(h, s.clamp(0.55, 0.85), l.clamp(0.58, 0.68)))
}
/// Same colour, only lighter where it would be lost on dark glass. A grey one stays grey.
pub fn readable(mut out: Color) -> Color {
    // Blues and violets look darker than their lightness says.
    for _ in 0..8 {
        if out.contrast(rgb(0x131318)) >= 5.0 {
            break;
        }
        out = out.mix(Color::WHITE, 0.08);
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub text: Color,
    pub dim: Color,
    pub faint: Color,
    /// Behind everything when Windows shows no transparency.
    pub solid: Color,
    /// The sheet the files lie on.
    pub sheet: Color,
    /// What opens above it.
    pub pop: Color,
    pub rim: Color,
    pub line: Color,
    /// Fields, and the empty part of bars.
    pub well: Color,
    /// Under the pointer.
    pub glow: Color,
    pub press: Color,
    pub accent: Color,
    pub on_accent: Color,
    /// Selected rows.
    pub chosen: Color,
    pub bad: Color,
}

impl Palette {
    pub fn new(dark: bool, accent: Color) -> Self {
        let (h, ..) = accent.hsl();
        if dark {
            let accent = readable(accent);
            Self {
                dark,
                text: rgb(0xf4f4f6),
                dim: Color::WHITE.alpha(0.62),
                faint: Color::WHITE.alpha(0.40),
                solid: Color::from_hsl(h, 0.10, 0.10),
                sheet: Color::WHITE.alpha(0.045),
                pop: Color::from_hsl(h, 0.10, 0.15),
                rim: Color::WHITE.alpha(0.11),
                line: Color::WHITE.alpha(0.07),
                well: Color::WHITE.alpha(0.075),
                glow: Color::WHITE.alpha(0.06),
                press: Color::WHITE.alpha(0.10),
                accent,
                on_accent: if accent.contrast(rgb(0x101014)) >= accent.contrast(Color::WHITE) { rgb(0x101014) } else { Color::WHITE },
                chosen: accent.alpha(0.24),
                bad: rgb(0xf87171),
            }
        } else {
            let mut accent = accent;
            while accent.contrast(Color::WHITE) < 4.5 {
                accent = accent.mix(Color::BLACK, 0.06);
            }
            Self {
                dark,
                text: rgb(0x17171b),
                dim: Color::BLACK.alpha(0.62),
                faint: Color::BLACK.alpha(0.45),
                solid: Color::from_hsl(h, 0.16, 0.95),
                sheet: Color::WHITE.alpha(0.62),
                pop: Color::from_hsl(h, 0.20, 0.985),
                rim: Color::BLACK.alpha(0.10),
                line: Color::BLACK.alpha(0.07),
                well: Color::BLACK.alpha(0.055),
                glow: Color::BLACK.alpha(0.045),
                press: Color::BLACK.alpha(0.08),
                accent,
                on_accent: Color::WHITE,
                chosen: accent.alpha(0.16),
                bad: rgb(0xc81e1e),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hsl_round_trip() {
        for c in [0x336699, 0xffcc00, 0x10ff80, 0x7f7f7f, 0xd76689] {
            let (h, s, l) = rgb(c).hsl();
            assert_eq!(Color::from_hsl(h, s, l).hex(), rgb(c).hex());
        }
    }
    #[test]
    fn text_is_readable_on_every_accent() {
        for h in (0..360).step_by(15) {
            for l in [0.15, 0.4, 0.8] {
                for dark in [true, false] {
                    let p = Palette::new(dark, Color::from_hsl(h as f32, 0.9, l));
                    assert!(p.text.contrast(p.solid) > 7.0 && p.text.contrast(p.pop) > 7.0);
                    assert!(p.on_accent.contrast(p.accent) > 3.0, "hue {h} dark {dark}");
                    // Selected rows are the accent laid over the sheet.
                    let row = p.solid.mix(p.accent, p.chosen.a);
                    assert!(p.text.contrast(Color { a: 1.0, ..row }) > 4.5, "hue {h} dark {dark}");
                }
            }
        }
    }
}
