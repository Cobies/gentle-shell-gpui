//! Gentle Shell's startup banner: the Cobies schnauzer mascot and the pixel
//! "Cobies" wordmark, drawn as real pixels instead of terminal glyphs. The
//! art and palettes come from gentle-pi `extensions/startup-banner.ts`
//! (`MASCOT_LARGE_RAW`, `TEXT_LOGO` and `BANNER_PALETTES`), with the same
//! `banner.json` semantics.

use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

use gpui_kit::*;

use crate::shared::themes;

const TEXT_LOGO: &[&str] = &[
    "  ██████      ██████    ████████    ██████████  ██████████    ████████",
    "██      ██  ██      ██  ██      ██      ██      ██          ██",
    "██          ██      ██  ██      ██      ██      ██          ██",
    "██          ██      ██  ████████        ██      ████████      ██████",
    "██          ██      ██  ██      ██      ██      ██                  ██",
    "██      ██  ██      ██  ██      ██      ██      ██                  ██",
    "  ██████      ██████    ████████    ██████████  ██████████  ████████",
];

/// The Cobies mascot from the project logo: a schnauzer in sunglasses, drawn
/// as braille contour art at 38x16 cells (`MASCOT_LARGE_RAW` in gentle-pi
/// `extensions/startup-banner.ts`). It takes the slot the historic `showRose`
/// setting still names, so an existing `banner.json` keeps working.
const MASCOT: &[&str] = &[
    "              ⢀⣠⣤⣦         ⢀⣦⣤⣀",
    "         ⢀⣀⣤⡶⠾⠛⢩⡿⢻⣧       ⢠⣿⠛⣾⠙⠻⠷⣦⣄⣀",
    "        ⢸⡟⠉⠁  ⢀⣾⠃ ⢻⣧⣀⣀⣀⣀⣀⣠⣿⠃ ⢹⣇   ⠉⠙⣿⠄",
    "        ⠈⢿⡄   ⣼⠏⢀⣴⢞⠉⠉⠉⠉⠉⠉⠉⢙⢶⣄⡀⢿⡄   ⣰⡟",
    "         ⠈⢿⡄ ⡰⣟⣼⡿⠿⡿⣿⣤   ⢠⣴⡿⡿⠿⣿⣌⣿⡀ ⣰⠟",
    "          ⠈⢛⣛⣽⣿⣿⣿⣿⣶⣦⣿⣿ ⢸⣿⣯⣶⣾⣿⣿⣿⣿⣟⣻⠋",
    "          ⢿⣿⠟⠉⣉⡭⠉⣍⡉⠙⢻⣄ ⢀⣼⠛⠉⣩⢭⣩⣍⠉⠙⢿⣿⠇",
    "           ⢿⡀ ⡿⢡⣦⠹⡇ ⢸⡿ ⠸⣷ ⢴⣻⣾⣿⣟⣦ ⣸⠇",
    "           ⠘⣧  ⠶⡶⠆ ⣠⡾⠁  ⠹⣦ ⢿⡽⢿⡽⠁⢠⡟",
    "            ⠈⠛⢶⣶⣶⣶⠾⢋⢀⣠⣤⣤⣀⢈⡻⢶⣶⣶⣶⠞⠋",
    "              ⠈⣫⣿⣥⣾⣿⡎⠿⠿⠿⠏⣿⣿⣶⣝⣯⡛",
    "              ⣰⡿⣿⣟⠁⠙⢷⣶⣂⣰⣶⠟⠁⠉⣿⣿⣷⡀",
    "              ⢹⣿⡟⠁   ⣸⡿⣿⡀   ⠈⣿⣿⠁",
    "              ⠘⣿⡇ ⢠⣼⣾⣿⣿⣿⣿⣾⣦⡀ ⣸⡿",
    "               ⠘⢷⣴⡟⣿⣿⠁  ⢙⣿⡟⣷⣴⠟⠁",
    "                 ⠈⠁⠈⠛⠻⣦⡶⠟⠋ ⠉⠁",
];

/// Columns of space between the mascot and the wordmark.
const GAP: f32 = 5.0;

/// One pixel of the wordmark: a terminal cell is 1×2 pixels.
#[derive(Clone, Copy)]
struct Pixel {
    x: u16,
    y: u16,
    /// When the pen reaches it, 0..=1 of the writing ([`pen_times`]).
    at: f32,
}

struct Art {
    logo: Vec<Pixel>,
    logo_size: (u16, u16),
    mascot: Vec<(u16, u16)>,
    /// When each `mascot` dot opens, 0..=1 of the bloom ([`bloom_times`]).
    mascot_at: Vec<f32>,
    mascot_size: (u16, u16),
}

static ART: LazyLock<Art> = LazyLock::new(|| {
    let mut cells = Vec::new();
    let mut logo_w = 0;
    for (row, line) in TEXT_LOGO.iter().enumerate() {
        for (col, ch) in line.chars().enumerate() {
            let (x, top, bottom) = (col as u16, row as u16 * 2, row as u16 * 2 + 1);
            let pixels: &[u16] = match ch {
                '▀' => &[top],
                '▄' => &[bottom],
                '█' => &[top, bottom],
                _ => &[],
            };
            for &y in pixels {
                cells.push((x, y));
                logo_w = logo_w.max(x + 1);
            }
        }
    }
    let times = pen_times(&cells, &cells);
    let logo: Vec<Pixel> = cells
        .iter()
        .zip(times)
        .map(|(&(x, y), at)| Pixel { x, y, at })
        .collect();

    // Braille U+2800: bits 0-2 and 6 are the left column (rows 0-3), 3-5 and 7 the right.
    const DOTS: [(u16, u16); 8] = [
        (0, 0),
        (0, 1),
        (0, 2),
        (1, 0),
        (1, 1),
        (1, 2),
        (0, 3),
        (1, 3),
    ];
    let mut mascot = Vec::new();
    let mut mascot_w = 0;
    for (row, line) in MASCOT.iter().enumerate() {
        for (col, ch) in line.chars().enumerate() {
            let code = ch as u32;
            if !(0x2800..=0x28FF).contains(&code) {
                continue;
            }
            let bits = code - 0x2800;
            for (bit, (dx, dy)) in DOTS.iter().enumerate() {
                if bits & (1 << bit) != 0 {
                    mascot.push((col as u16 * 2 + dx, row as u16 * 4 + dy));
                    mascot_w = mascot_w.max(col as u16 * 2 + dx + 1);
                }
            }
        }
    }
    let mascot_size = (mascot_w, MASCOT.len() as u16 * 4);
    Art {
        logo,
        logo_size: (logo_w, TEXT_LOGO.len() as u16 * 2),
        mascot_at: bloom_times(&mascot, mascot_size),
        mascot,
        mascot_size,
    }
});

/// When a pen writing the wordmark reaches each of `pixels`, 0..=1. It sweeps
/// left to right at a steady ink rate: it takes its time over the letters'
/// dense strokes, glides through thin joins, and lifts for a breath over the
/// blanks between letters and words. `ink` sets the pace.
fn pen_times(ink: &[(u16, u16)], pixels: &[(u16, u16)]) -> Vec<f32> {
    /// Time for a column the pen only passes through.
    const TRAVEL: f32 = 2.0;
    /// Time for a blank column: the pen lifts and moves on.
    const LIFT: f32 = 12.0;
    let columns = pixels.iter().map(|&(x, _)| x as usize).max().unwrap_or(0) + 1;
    let mut weight = vec![0f32; columns];
    for &(x, _) in ink {
        weight[x as usize] += 1.0;
    }
    let first = ink.iter().map(|&(x, _)| x as usize).min().unwrap_or(0);
    for (i, w) in weight.iter_mut().enumerate() {
        *w = if i < first {
            0.0
        } else if *w == 0.0 {
            LIFT
        } else {
            *w + TRAVEL
        };
    }
    let mut start = Vec::with_capacity(columns);
    let mut total = 0.0;
    for w in &weight {
        start.push(total);
        total += w;
    }
    pixels
        .iter()
        .map(|&(x, _)| (start[x as usize] / total).clamp(0.0, 1.0))
        .collect()
}

/// When each mascot dot opens, 0..=1: from the head outward, so the face draws
/// first and the paws come last.
fn bloom_times(dots: &[(u16, u16)], (w, h): (u16, u16)) -> Vec<f32> {
    let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.32);
    let dist = |&(x, y): &(u16, u16)| ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
    let far = dots.iter().map(dist).fold(1f32, f32::max);
    dots.iter().map(|d| dist(d) / far).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BannerConfig {
    pub show_rose: bool,
    pub show_text_logo: bool,
    pub palette: Palette,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Palette {
    Cobies,
    Pink,
    Cyan,
    Yellow,
    Green,
}

impl Palette {
    /// (mascot, fresh ink, settled ink)
    fn colors(self) -> (Rgba, Rgba, Rgba) {
        let c = |r: u32, g: u32, b: u32| rgb((r << 16) | (g << 8) | b);
        match self {
            Self::Cobies => (c(0, 251, 163), c(0, 251, 163), c(0, 205, 246)),
            Self::Pink => (c(255, 118, 195), c(255, 138, 206), c(255, 140, 210)),
            Self::Cyan => (c(95, 210, 255), c(105, 220, 255), c(130, 225, 255)),
            Self::Yellow => (c(255, 210, 95), c(255, 215, 105), c(255, 225, 135)),
            Self::Green => (c(110, 220, 145), c(120, 230, 150), c(145, 240, 170)),
        }
    }
}

impl Default for BannerConfig {
    fn default() -> Self {
        Self {
            show_rose: true,
            show_text_logo: true,
            palette: Palette::Cobies,
        }
    }
}

/// A solid theme's banner colors: the mascot is drawn in `petal` (the theme's
/// accent — what `ui::petal()` reads) and the wordmark in its `fg`. Other
/// themes keep the palette `banner.json` chose, so this only runs for solid
/// ones.
fn solid_colors(petal: Hsla, fg: Hsla) -> (Hsla, Hsla, Hsla) {
    (petal, fg, fg)
}

/// `<config>/banner.json`, tolerant like the launcher's own read: missing or
/// malformed fields fall back to the defaults.
pub fn read_config(config_home: &Path) -> BannerConfig {
    let default = BannerConfig::default();
    let Ok(raw) = std::fs::read_to_string(config_home.join("banner.json")) else {
        return default;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return default;
    };
    BannerConfig {
        show_rose: value["showRose"].as_bool().unwrap_or(default.show_rose),
        show_text_logo: value["showTextLogo"]
            .as_bool()
            .unwrap_or(default.show_text_logo),
        palette: match value["color"].as_str() {
            Some("pink") => Palette::Pink,
            Some("cyan") => Palette::Cyan,
            Some("yellow") => Palette::Yellow,
            Some("green") => Palette::Green,
            _ => Palette::Cobies,
        },
    }
}

/// The mascot's dots (x, y in dot units) and its size, for other effects that
/// draw it (the max-effort surge).
pub fn mascot() -> (&'static [(u16, u16)], (u16, u16)) {
    (&ART.mascot, ART.mascot_size)
}

/// Gentle Shell's pixel mascot, `height` px tall, in `color`.
pub fn pixel_mascot(height: f32, color: Hsla) -> impl IntoElement {
    let (dots, (width, rows)) = mascot();
    let dot = height / rows.max(1) as f32;
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let side = px((dot * 0.55).max(1.0));
            // One layer: hundreds of dots don't each take a place in the
            // window's draw order.
            window.paint_layer(bounds, |window| {
                for &(x, y) in dots {
                    let origin = point(
                        bounds.origin.x + px(x as f32 * dot),
                        bounds.origin.y + px(y as f32 * dot),
                    );
                    window.paint_quad(fill(Bounds::new(origin, size(side, side)), color));
                }
            });
        },
    )
    .w(px(width as f32 * dot))
    .h(px(height))
}

/// How long the banner takes to bloom and write itself: drive `reveal` from
/// 0 to 1 over this, linearly (the pacing is inside [`banner`]).
pub const WRITE: Duration = Duration::from_millis(2600);

/// Share of `reveal` the mascot blooms over.
const BLOOM_UNTIL: f32 = 0.5;
/// Share of `reveal` before the pen touches down.
const PEN_FROM: f32 = 0.14;
/// How long, in pen time, a fresh stroke glows like wet ink.
const WET: f32 = 0.09;
/// Pen time past the last pixel, so the final strokes dry too.
const PEN_TAIL: f32 = WET + 0.03;
/// The mascot's float while the banner writes itself: a slow rise and fall
/// (in wordmark pixels) and a sway (in radians), each with its period in
/// seconds, easing to rest from this share of `reveal` on.
const BOB: (f32, f32) = (0.9, 5.2);
const SWAY: (f32, f32) = (0.022, 7.3);
const SETTLE_FROM: f32 = 0.6;

fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// `color` lit toward a pale, glowing tint by `by` (0..=1).
fn lighten(color: Hsla, by: f32) -> Hsla {
    Hsla {
        l: color.l + (0.97 - color.l) * by,
        s: color.s * (1.0 - 0.35 * by),
        ..color
    }
}

/// `from` mixed toward `to` by `t` (0..=1), component by component.
fn blend(from: Hsla, to: Hsla, t: f32) -> Hsla {
    let t = t.clamp(0.0, 1.0);
    Hsla {
        h: from.h + (to.h - from.h) * t,
        s: from.s + (to.s - from.s) * t,
        l: from.l + (to.l - from.l) * t,
        a: from.a + (to.a - from.a) * t,
    }
}

/// The banner at `scale` px per wordmark pixel. With `reveal` going 0 → 1
/// over [`WRITE`], the mascot blooms from its head outward while a pen writes
/// the wordmark left to right, each column glowing like fresh ink before it
/// settles. Meanwhile the mascot floats (it rises, sways, and a glint crosses
/// it) and comes to rest as the writing ends. Every motion follows `reveal`,
/// so a finished banner is still and asks for no frames; with reduced motion
/// the mascot doesn't float at all.
pub fn banner(config: BannerConfig, scale: f32, reveal: f32) -> impl IntoElement {
    let art = &*ART;
    // A solid theme tints the banner in its own colors; every other theme
    // keeps the palette banner.json chose (which stays read-only).
    let (mascot_base, fresh, settled) = if themes::solid() {
        // The petal is the theme's accent (the same color; the palette only
        // carries it under `accent`).
        let (petal, fg) = themes::palette(|p| (p.accent, p.fg));
        solid_colors(petal, fg)
    } else {
        let (mascot_color, fresh, settled) = config.palette.colors();
        (
            Hsla::from(mascot_color),
            Hsla::from(fresh),
            Hsla::from(settled),
        )
    };
    let logo_size = size(
        px(art.logo_size.0 as f32 * scale),
        px(art.logo_size.1 as f32 * scale),
    );
    // Laid out like Pi's side-by-side header: a terminal cell is one wordmark
    // pixel wide and two tall, and holds 2×4 braille dots, so a dot is half a
    // pixel; the mascot's 16 braille rows stand beside the 7 wordmark rows.
    let dot = scale / 2.0;
    let mascot_size = size(
        px(art.mascot_size.0 as f32 * dot),
        px(art.mascot_size.1 as f32 * dot),
    );
    let reveal = reveal.clamp(0.0, 1.0);

    let mascot_art = canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            use std::f32::consts::TAU;
            let still = cx.reduce_motion();
            let t = reveal * WRITE.as_secs_f32();
            let float = if still {
                0.0
            } else {
                1.0 - smoothstep((reveal - SETTLE_FROM) / (1.0 - SETTLE_FROM))
            };
            let bob = (t * TAU / BOB.1).sin() * BOB.0 * scale * float;
            let sway = (t * TAU / SWAY.1).sin() * SWAY.0 * float;
            let (sin, cos) = sway.sin_cos();
            // One glint sweeps the diagonal, from off one corner to past the
            // other, as the banner writes.
            let glint = reveal * 1.8 - 0.4;
            let (w, h) = (ART.mascot_size.0 as f32, ART.mascot_size.1 as f32);
            // It sways about its middle.
            let (pivot_x, pivot_y) = (w * 0.5, h * 0.32);
            let bloom = reveal / BLOOM_UNTIL;
            let side = px((dot * 0.55).max(1.0));
            // One layer: the mascot's dots and the wordmark's pixels are
            // thousands of quads, which each took a place in the window's
            // draw order on every frame the conversation drew.
            window.paint_layer(bounds, |window| {
                for (i, &(x, y)) in ART.mascot.iter().enumerate() {
                    let open = smoothstep((bloom - ART.mascot_at[i] * 0.75) / 0.25);
                    if open <= 0.0 {
                        continue;
                    }
                    // The dots spread out as they appear.
                    let unfold = 0.82 + 0.18 * open;
                    let (dx, dy) = ((x as f32 - pivot_x) * unfold, (y as f32 - pivot_y) * unfold);
                    let (rx, ry) = (pivot_x + dx * cos - dy * sin, pivot_y + dx * sin + dy * cos);
                    let along = (x as f32 / w + y as f32 / h) * 0.5;
                    let shine = if still {
                        0.0
                    } else {
                        (1.0 - ((along - glint) / 0.12).abs()).max(0.0).powi(2) * 0.35
                    };
                    let base = Hsla {
                        l: mascot_base.l.min(0.95),
                        a: open,
                        ..mascot_base
                    };
                    let origin = point(
                        bounds.origin.x + px(rx * dot),
                        bounds.origin.y + px(ry * dot + bob),
                    );
                    window.paint_quad(fill(
                        Bounds::new(origin, size(side, side)),
                        lighten(base, shine),
                    ));
                }
            });
        },
    )
    .w(mascot_size.width)
    .h(mascot_size.height);

    let logo = canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            // The pen eases in and out, like a hand starting and finishing a
            // signature; its pace along the word is in each pixel's `at`.
            let pen = ((reveal - PEN_FROM) / (1.0 - PEN_FROM)).clamp(0.0, 1.0);
            let pen = (0.5 - 0.5 * (pen * std::f32::consts::PI).cos()) * (1.0 + PEN_TAIL);
            let side = size(px(scale), px(scale));
            window.paint_layer(bounds, |window| {
                for p in &ART.logo {
                    let since = pen - p.at;
                    if since <= 0.0 {
                        continue;
                    }
                    // Fresh ink is the palette's bright tone; it settles to the
                    // final one as it dries, like Pi's startup banner.
                    let dry = smoothstep(since / WET);
                    let wet = 1.0 - (since / WET).clamp(0.0, 1.0);
                    let color = Hsla {
                        a: smoothstep(since / 0.02),
                        ..lighten(blend(fresh, settled, dry), wet * 0.75)
                    };
                    if color.a <= 0.0 {
                        continue;
                    }
                    let origin = point(
                        bounds.origin.x + px(p.x as f32 * scale),
                        bounds.origin.y + px(p.y as f32 * scale),
                    );
                    window.paint_quad(fill(Bounds::new(origin, side), color));
                }
            });
        },
    )
    .w(logo_size.width)
    .h(logo_size.height);

    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(scale * GAP))
        .when(config.show_rose, |d| d.child(mascot_art))
        .when(config.show_text_logo, |d| d.child(logo))
}

use gpui_kit::prelude::FluentBuilder as _;

#[cfg(test)]
mod tests {
    use super::{ART, BannerConfig, MASCOT, Palette, bloom_times, pen_times, read_config};

    #[test]
    fn pen_writes_left_to_right_and_lifts_over_blank_columns() {
        // Two strokes on one row, a blank stretch between them.
        let ink = [(0, 0), (1, 0), (2, 0), (12, 0), (13, 0)];
        let at = pen_times(&ink, &ink);
        assert!(at.windows(2).all(|w| w[0] < w[1]), "{at:?}");
        assert!(at.iter().all(|t| (0.0..=1.0).contains(t)));
        // Crossing the blank takes longer than writing a pixel.
        assert!(at[3] - at[2] > 3.0 * (at[2] - at[1]), "{at:?}");

        // The real wordmark: the C is done before the S starts.
        let c = ART.logo.iter().filter(|p| p.x < 12);
        let s = ART.logo.iter().filter(|p| p.x > 55);
        let c_end = c.map(|p| p.at).fold(0f32, f32::max);
        let s_start = s.map(|p| p.at).fold(1f32, f32::min);
        assert!(c_end < s_start, "{c_end} vs {s_start}");
    }

    #[test]
    fn mascot_blooms_from_its_head_outward() {
        let dots = [(10, 6), (10, 18), (0, 0)];
        let at = bloom_times(&dots, (20, 20));
        assert!(at[0] < at[1] && at[1] < at[2], "{at:?}");
    }

    #[test]
    fn art_decodes_to_pixels() {
        let art = &*ART;
        assert_eq!(art.logo_size, (70, 14));
        assert!(art.logo.len() > 100);
        // `⣿` sets all eight dots.
        assert!(art.mascot.len() > 200);
        assert_eq!(art.mascot_size.1, MASCOT.len() as u16 * 4);
        assert!(
            art.mascot
                .iter()
                .all(|&(x, y)| x < art.mascot_size.0 && y < art.mascot_size.1)
        );
    }

    #[test]
    fn solid_banner_colors_paint_the_mascot_in_the_petal_and_the_wordmark_in_the_fg() {
        use gpui_kit::hsla;
        let petal = hsla(330. / 360., 0.85, 0.62, 1.);
        let fg = hsla(240. / 360., 0.03, 0.93, 1.);
        // The mascot is drawn in the petal passed in and the wordmark in the fg.
        let (mascot, fresh, settled) = super::solid_colors(petal, fg);
        assert_eq!((mascot.h, mascot.s, mascot.l), (petal.h, petal.s, petal.l));
        assert_eq!((fresh.h, fresh.s, fresh.l), (fg.h, fg.s, fg.l));
        assert_eq!((settled.h, settled.s, settled.l), (fg.h, fg.s, fg.l));
    }

    #[test]
    fn config_falls_back_per_field() {
        let dir = std::env::temp_dir().join(format!("gs-banner-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(read_config(&dir), BannerConfig::default());
        std::fs::write(
            dir.join("banner.json"),
            r#"{"showRose":false,"color":"cyan"}"#,
        )
        .unwrap();
        assert_eq!(
            read_config(&dir),
            BannerConfig {
                show_rose: false,
                show_text_logo: true,
                palette: Palette::Cyan
            }
        );
        std::fs::write(dir.join("banner.json"), r#"{"color":"pink"}"#).unwrap();
        assert_eq!(read_config(&dir).palette, Palette::Pink);
        std::fs::write(dir.join("banner.json"), r#"{"color":"cobies"}"#).unwrap();
        assert_eq!(read_config(&dir).palette, Palette::Cobies);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
