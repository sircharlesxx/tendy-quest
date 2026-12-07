//! 8-bit stairwell intro to the Casino (B route of the Pub 217 portal cutscene).
//!
//! After the crew follows the cloaked sage behind the bar and down the steps, the screen cuts to
//! a flat, side-on pixel-art scene: Stan (holding a lantern), TJ, Nate, Glenn and Derek standing in a
//! line on stone steps that descend along a mossy gold-brick wall. Everything is drawn in code
//! into a 192x108 image shown full-screen with nearest-neighbour sampling. The scene is still;
//! only the lantern flame and its dithered light flicker. NES-style typewriter text box and a
//! chiptune score play over it, then it fades into the Casino.
//!
//! Runs inside `GameState::PubPortalCutscene`: `pub_portal` sets `SpiralIntroState::requested`
//! when the steps beat ends and stops driving its own scene while this one is active.

use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssetUsages;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::audio::{is_voice_speaking, play_chiptune_music, play_sfx, speak_voice, stop_voice};
use crate::state::GameState;
use crate::transition::{SceneTransition, sim_running};

/// Pixel canvas (16:9).
const W: usize = 192;
const H: usize = 108;

/// Side-view stairs descending to the right: step `i` spans `X0 + i*STEP_W` and its top is at
/// `Y0 + i*RISE`.
const STEP_W: i32 = 20;
const RISE: i32 = 5;
const X0: i32 = -40;
const Y0: i32 = 30;
const STEP_COUNT: i32 = 14;
/// Left edge of the spiral's central pillar.
const PILLAR_X: i32 = W as i32 - 22;

/// Typewriter speed (characters per second) and fade-out before the Casino.
const TYPE_CPS: f32 = 40.0;
const FADE_SECS: f32 = 1.4;

/// (speaker, line, voice, min_seconds).
const SPIRAL_LINES: [(&str, &str, &str, f32); 2] = [
    (
        "NARRATOR",
        "The steps twist down and down, deeper than any pub cellar has a right to go...",
        "narrator",
        6.0,
    ),
    (
        "NARRATOR",
        "Ancient gold brick weeps with moss. While the hooded figure has somehow escaped your grasp, far below the faint jingle of slot machines and old jazz eases your mind.",
        "narrator",
        8.0,
    ),
];

type Rgb = [f32; 3];

const fn rgb(r: f32, g: f32, b: f32) -> Rgb {
    [r, g, b]
}

const OUTLINE: Rgb = rgb(0.07, 0.05, 0.07);
const SKIN: Rgb = rgb(0.92, 0.72, 0.57);
const SKIN_SHADE: Rgb = rgb(0.74, 0.52, 0.40);
const EYE_WHITE: Rgb = rgb(0.98, 0.98, 0.96);
const PUPIL: Rgb = rgb(0.06, 0.05, 0.08);
const MOUTH: Rgb = rgb(0.55, 0.18, 0.18);
const LENS: Rgb = rgb(0.68, 0.86, 1.0);
const WHITE: Rgb = rgb(0.92, 0.93, 0.96);

// --- Sprites (16 wide, bottom row = feet). '.' is transparent. ---

/// Stan: red/black buffalo-plaid onesie with the hood up, brown hair, black shoes.
const STAN: [&str; 29] = [
    ".....KKKKKK.....",
    "....KPPPPPPK....",
    "...KPPHHHHPPK...",
    "..KPPHHHHHHPPK..",
    "..KPPSSSSSSPPK..",
    "..KPSWBSSWBSPK..",
    "..KPSSSSSSSSPK..",
    "..KPSSSMMSSSPK..",
    "...KPSSSSSSPK...",
    "...KPPPPPPPPK...",
    "..KPPPPPZPPPPK..",
    ".KPPPPPPZPPPPPK.",
    ".KPPKPPPZPPKPPK.",
    ".KPPKPPPZPPKPPK.",
    ".KPPKPPPZPPKPPK.",
    ".KSSKPPPZPPKSSK.",
    ".KKKKPPPZPPKKKK.",
    "....KPPPZPPPK...",
    "....KPPPPPPPK...",
    "....KPPPKPPPK...",
    "....KPPPKPPPK...",
    "....KPPPKPPPK...",
    "....KPPPKPPPK...",
    "....KPPPKPPPK...",
    "....KPPPKPPPK...",
    "....KCCCKCCCK...",
    "...KDDDDKDDDDK..",
    "...KOOOOKOOOOK..",
    "...KKKKKKKKKKK..",
];

/// TJ: glasses, navy shirt with a white collar, dark pants, white cast on his broken ankle.
const TJ: [&str; 27] = [
    ".....KKKKKK.....",
    "....KHHHHHHK....",
    "...KHHHHHHHHK...",
    "...KHSSSSSSHK...",
    "...KGGGSSGGGK...",
    "...KGLBGGLBGK...",
    "...KSSSSSSSSK...",
    "...KSSSMMSSSK...",
    "....KSSSSSSK....",
    "...KKCCSSCCKK...",
    "..KTTTCCCCTTTK..",
    ".KTTTTTCCTTTTTK.",
    ".KTTKTTTTTTKTTK.",
    ".KTTKTTTTTTKTTK.",
    ".KTTKTTTTTTKTTK.",
    ".KSSKTTTTTTKSSK.",
    ".KKKKTTTTTTKKKK.",
    "....KJJJJJJJK...",
    "....KJJJKJJJK...",
    "....KJJJKJJJK...",
    "....KJJJKJJJK...",
    "....KJJJKJJJK...",
    "....KJJJKJJJK...",
    "....KJJJKAAAK...",
    "...KDDDDKAAAAK..",
    "...KDDDDKAAAAK..",
    "...KKKKKKKKKKK..",
];

/// Nate: navy cap with a white front, glasses, brown beard, navy jacket with white trim,
/// jeans and white shoes.
const NATE: [&str; 27] = [
    "......KKKK......",
    ".....KNNNNK.....",
    "....KNwwwwNK....",
    "...KNNNNNNNNK...",
    "..KKKKKKKKKKKK..",
    "...KSSSSSSSSK...",
    "...KGLBGGLBGK...",
    "...KSSSSSSSSK...",
    "...KRSSMMSSRK...",
    "...KRRRRRRRRK...",
    "....KRRRRRRK....",
    "..KJJJJwJJJJK...",
    ".KJJJJJwJJJJJK..",
    ".KJJKJJwJJKJJK..",
    ".KJJKJJwJJKJJK..",
    ".KJJKJJwJJKJJK..",
    ".KSSKJJwJJKSSK..",
    ".KKKKJJwJJKKKK..",
    "....KEEEEEEEK...",
    "....KEEEKEEEK...",
    "....KEEEKEEEK...",
    "....KEEEKEEEK...",
    "....KEEEKEEEK...",
    "....KEEEKEEEK...",
    "...KwwwwKwwwwK..",
    "...KwwwwKwwwwK..",
    "...KKKKKKKKKKK..",
];

/// Glenn: short black hair, black tank top with big bare arms, shorts and red shoes.
const GLENN: [&str; 27] = [
    "................",
    "....KKKKKKKK....",
    "...KHHHHHHHHK...",
    "...KHSSSSSSHK...",
    "...KSWBSSWBSK...",
    "...KSSSSSSSSK...",
    "...KSSSMMSSSK...",
    "....KSSSSSSK....",
    "..KKKKSSSSKKKK..",
    ".KSSKTTTTTTKSSK.",
    "KSSSKTTTTTTKSSSK",
    "KSSSKTTTTTTKSSSK",
    "KSSSKTTTTTTKSSSK",
    "KsSSKTTTTTTKSSsK",
    ".KSSKTTTTTTKSSK.",
    ".KSSKTTTTTTKSSK.",
    ".KKKKJJJJJJKKKK.",
    "....KJJJJJJK....",
    "....KJJJKJJJK...",
    "....KSSSKSSSK...",
    "....KSSSKSSSK...",
    "....KSSSKSSSK...",
    "....KSSSKSSSK...",
    "....KSSSKSSSK...",
    "...KRRRRKRRRRK..",
    "...KRRRRKRRRRK..",
    "...KKKKKKKKKKK..",
];

/// Derek: grey hoodie (hood bunched at the shoulders, drawstrings, kangaroo pocket), beard,
/// dark hair, navy pants and black shoes.
const DEREK: [&str; 27] = [
    "................",
    ".....KKKKKK.....",
    "....KHHHHHHK....",
    "...KHHHHHHHHK...",
    "...KHSSSSSSHK...",
    "...KSWBSSWBSK...",
    "...KSSSSSSSSK...",
    "...KRSSMMSSRK...",
    "...KRRRRRRRRK...",
    "....KRRRRRRK....",
    "..KDDKRRRRKDDK..",
    ".KTTTTTTTTTTTTK.",
    ".KTTKTTLLTTKTTK.",
    ".KTTKTTLLTTKTTK.",
    ".KTTKTTTTTTKTTK.",
    ".KTTKDDDDDDKTTK.",
    ".KSSKDDDDDDKSSK.",
    ".KKKKTTTTTTKKKK.",
    "....KJJJJJJJK...",
    "....KJJJKJJJK...",
    "....KJJJKJJJK...",
    "....KJJJKJJJK...",
    "....KJJJKJJJK...",
    "....KJJJKJJJK...",
    "...KXXXXKXXXXK..",
    "...KXXXXKXXXXK..",
    "...KKKKKKKKKKK..",
];

/// Lantern Stan holds out at his side; `Y` is the lit amber glass, `F` the flame.
const LANTERN: [&str; 8] = [
    "..K..",
    ".KKK.",
    "KYYYK",
    "KYFYK",
    "KYFYK",
    "KYYYK",
    ".KKK.",
    "..K..",
];

fn stan_color(c: char, x: usize, y: usize) -> Option<Rgb> {
    Some(match c {
        'P' => {
            // Buffalo plaid: 2px checks of red and black, dark red where they cross
            let (cx, cy) = ((x / 2) % 2 == 0, (y / 2) % 2 == 0);
            match (cx, cy) {
                (true, true) => rgb(0.80, 0.09, 0.11),
                (false, false) => rgb(0.07, 0.05, 0.06),
                _ => rgb(0.46, 0.05, 0.07),
            }
        }
        'H' => rgb(0.42, 0.25, 0.13),
        'Z' => rgb(0.22, 0.22, 0.25),
        'C' => rgb(0.09, 0.09, 0.10),
        'D' => rgb(0.12, 0.12, 0.14),
        'O' => rgb(0.48, 0.48, 0.50),
        _ => return None,
    })
}

fn tj_color(c: char, _x: usize, _y: usize) -> Option<Rgb> {
    Some(match c {
        'H' => rgb(0.20, 0.13, 0.09),
        'G' => rgb(0.08, 0.08, 0.10),
        'L' => LENS,
        'C' => rgb(0.86, 0.90, 0.96),
        'T' => rgb(0.20, 0.31, 0.47),
        'J' => rgb(0.15, 0.16, 0.21),
        'D' => rgb(0.28, 0.21, 0.17),
        'A' => WHITE,
        _ => return None,
    })
}

fn nate_color(c: char, _x: usize, _y: usize) -> Option<Rgb> {
    Some(match c {
        'N' => rgb(0.09, 0.16, 0.38),
        'w' => WHITE,
        'G' => rgb(0.08, 0.08, 0.10),
        'L' => LENS,
        'R' => rgb(0.30, 0.18, 0.10),
        'J' => rgb(0.15, 0.26, 0.48),
        'E' => rgb(0.18, 0.25, 0.42),
        _ => return None,
    })
}

fn glenn_color(c: char, _x: usize, _y: usize) -> Option<Rgb> {
    Some(match c {
        'H' => rgb(0.05, 0.05, 0.06),
        'T' => rgb(0.11, 0.11, 0.15),
        'J' => rgb(0.18, 0.20, 0.27),
        'R' => rgb(0.92, 0.18, 0.22),
        _ => return None,
    })
}

fn derek_color(c: char, _x: usize, _y: usize) -> Option<Rgb> {
    Some(match c {
        'H' => rgb(0.22, 0.15, 0.10),
        'R' => rgb(0.16, 0.11, 0.08),
        'T' => rgb(0.30, 0.31, 0.35),
        'D' => rgb(0.18, 0.19, 0.22),
        'L' => rgb(0.80, 0.82, 0.86),
        'J' => rgb(0.14, 0.17, 0.26),
        'X' => rgb(0.08, 0.08, 0.09),
        _ => return None,
    })
}

fn common_color(c: char) -> Option<Rgb> {
    Some(match c {
        'K' => OUTLINE,
        'S' => SKIN,
        's' => SKIN_SHADE,
        'W' => EYE_WHITE,
        'B' => PUPIL,
        'M' => MOUTH,
        _ => return None,
    })
}

/// Cheap deterministic hash for brick colours and moss placement.
fn hash2(a: i32, b: i32) -> u32 {
    let mut h = (a as u32).wrapping_mul(374_761_393) ^ (b as u32).wrapping_mul(668_265_263);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^ (h >> 16)
}

fn step_top(i: i32) -> i32 {
    Y0 + i * RISE
}

fn step_center_x(i: i32) -> i32 {
    X0 + i * STEP_W + STEP_W / 2
}

/// The static, unlit scene (wall, moss, stairs and the four sprites) plus where the lantern is.
struct Scene8 {
    base: Vec<Rgb>,
    lantern_origin: (i32, i32),
    light: (f32, f32),
}

fn put(base: &mut [Rgb], x: i32, y: i32, c: Rgb) {
    if x >= 0 && y >= 0 && (x as usize) < W && (y as usize) < H {
        base[y as usize * W + x as usize] = c;
    }
}

/// Draws a sprite standing on step `step` (feet on the step top); returns its top-left corner.
fn blit(base: &mut [Rgb], rows: &[&str], step: i32, color: fn(char, usize, usize) -> Option<Rgb>) -> (i32, i32) {
    let feet = step_top(step);
    let left = step_center_x(step) - 8;
    let top = feet - rows.len() as i32;
    for (sy, row) in rows.iter().enumerate() {
        for (sx, ch) in row.chars().enumerate() {
            if ch == '.' {
                continue;
            }
            let x = left + sx as i32;
            let y = top + sy as i32;
            if let Some(c) = common_color(ch).or_else(|| color(ch, x.max(0) as usize, y.max(0) as usize)) {
                put(base, x, y, c);
            }
        }
    }
    (left, top)
}

fn build_scene() -> Scene8 {
    let mut base = vec![rgb(0.10, 0.07, 0.04); W * H];

    // --- Gold brick wall (16x8 bricks, staggered, dark mortar, bevel shading, moss) ---
    let golds = [
        rgb(0.80, 0.62, 0.26),
        rgb(0.72, 0.54, 0.21),
        rgb(0.86, 0.70, 0.32),
        rgb(0.66, 0.50, 0.20),
        rgb(0.76, 0.58, 0.24),
    ];
    let mortar = rgb(0.17, 0.11, 0.06);
    let moss = [rgb(0.24, 0.44, 0.15), rgb(0.36, 0.56, 0.19), rgb(0.48, 0.62, 0.22)];
    for y in 0..H as i32 {
        let row = y / 8;
        let off = if row % 2 == 0 { 0 } else { 8 };
        for x in 0..W as i32 {
            let bx = (x + off) / 16;
            let lx = (x + off) % 16;
            let ly = y % 8;
            if lx == 15 || ly == 7 {
                put(&mut base, x, y, mortar);
                continue;
            }
            let h = hash2(bx, row);
            let mut c = golds[(h % golds.len() as u32) as usize];
            let shade = if ly == 0 || lx == 0 {
                0.16
            } else if ly == 6 || lx == 14 {
                -0.18
            } else if hash2(x, y) % 9 == 0 {
                -0.08
            } else {
                0.0
            };
            for ch in &mut c {
                *ch = (*ch + shade * *ch).clamp(0.0, 1.0);
            }
            // Mossy bricks: green creeping in from the top edge with a ragged boundary
            if h % 100 < 14 {
                let depth = 2 + (hash2(x, row) % 4) as i32;
                if ly < depth {
                    c = moss[(hash2(x, y) % 3) as usize];
                }
            }
            put(&mut base, x, y, c);
        }
    }
    // Moss drips running down the wall
    for k in 0..30 {
        let h = hash2(k, 77);
        let x = (h % W as u32) as i32;
        let y0 = ((h / 7) % (H as u32 - 30)) as i32;
        let len = 3 + (h % 11) as i32;
        for dy in 0..len {
            let c = if dy == len - 1 { moss[2] } else { moss[(dy % 2) as usize] };
            put(&mut base, x, y0 + dy, c);
        }
    }
    // Dark stone band across the top of the stairwell, with moss hanging off it
    for y in 0..8 {
        for x in 0..W as i32 {
            let block = ((x / 10) + y / 4) % 2 == 0;
            let c = if y == 7 {
                OUTLINE
            } else if block {
                rgb(0.30, 0.22, 0.12)
            } else {
                rgb(0.24, 0.17, 0.09)
            };
            put(&mut base, x, y, c);
        }
    }
    for k in 0..16 {
        let h = hash2(k, 5);
        let x = (h % W as u32) as i32;
        let len = 2 + (h % 6) as i32;
        for dy in 0..len {
            put(&mut base, x, 8 + dy, moss[(k % 3) as usize]);
        }
    }

    // --- Stone steps descending to the right ---
    let stone_top = rgb(0.70, 0.60, 0.42);
    let stone_lip = rgb(0.56, 0.47, 0.33);
    let stone = rgb(0.40, 0.33, 0.25);
    let stone_dark = rgb(0.28, 0.22, 0.16);
    for i in 0..STEP_COUNT {
        let x0 = X0 + i * STEP_W;
        let top = step_top(i);
        for x in x0..x0 + STEP_W {
            for y in top..H as i32 {
                let ly = y - top;
                let c = if ly == 0 {
                    stone_top
                } else if ly == 1 {
                    stone_lip
                } else if x == x0 + STEP_W - 1 || ly % 6 == 0 || ((x - x0) % 12 == 0 && ly % 12 < 6) {
                    stone_dark
                } else {
                    stone
                };
                put(&mut base, x, y, c);
            }
            put(&mut base, x, top - 1, OUTLINE);
        }
        // Moss tufts on some step edges
        if hash2(i, 3) % 3 == 0 {
            for x in x0 + 2..x0 + 6 {
                put(&mut base, x, top - 1, moss[1]);
            }
        }
    }

    // --- Curved central pillar of the spiral at the right edge ---
    for y in 0..H as i32 {
        for x in PILLAR_X..W as i32 {
            let lx = x - PILLAR_X;
            let course = (y / 6) % 2;
            let c = if lx == 0 {
                OUTLINE
            } else if y % 6 == 5 || (lx + course * 4) % 8 == 0 {
                rgb(0.20, 0.14, 0.08)
            } else if lx < 6 {
                rgb(0.62, 0.47, 0.20)
            } else if lx < 16 {
                rgb(0.50, 0.37, 0.16)
            } else {
                rgb(0.34, 0.25, 0.11)
            };
            put(&mut base, x, y, c);
        }
    }

    // --- Party on the steps, against the wall: Derek (top), Glenn, Nate, TJ, Stan in front ---
    blit(&mut base, &DEREK, 5, derek_color);
    blit(&mut base, &GLENN, 6, glenn_color);
    blit(&mut base, &NATE, 7, nate_color);
    blit(&mut base, &TJ, 8, tj_color);
    let (stan_left, stan_top) = blit(&mut base, &STAN, 9, stan_color);

    // Arm held out to the lantern hanging at Stan's side
    for dx in 13..16 {
        put(&mut base, stan_left + dx, stan_top + 15, SKIN);
    }
    let lantern_origin = (stan_left + 15, stan_top + 15);
    let light = (lantern_origin.0 as f32 + 2.5, lantern_origin.1 as f32 + 4.0);
    Scene8 { base, lantern_origin, light }
}

/// 4x4 Bayer matrix for ordered dithering of the light bands.
const BAYER: [[f32; 4]; 4] = [
    [0.0, 8.0, 2.0, 10.0],
    [12.0, 4.0, 14.0, 6.0],
    [3.0, 11.0, 1.0, 9.0],
    [15.0, 7.0, 13.0, 5.0],
];

/// Lights the still scene with the flickering lantern (banded, dithered falloff plus a warm halo)
/// and writes RGBA8 pixels.
fn render_frame(scene: &Scene8, t: f32, out: &mut [u8]) {
    let flicker = 1.0 + (t * 11.0).sin() * 0.05 + (t * 23.7).sin() * 0.035 + (t * 5.3).sin() * 0.04;
    let radius = 118.0 * (0.97 + 0.03 * flicker);
    let (lx, ly) = scene.light;
    let levels = 6.0;
    for y in 0..H {
        for x in 0..W {
            let dx = x as f32 - lx;
            let dy = (y as f32 - ly) * 1.15;
            let d = (dx * dx + dy * dy).sqrt();
            let fall = (1.0 - d / radius).clamp(0.0, 1.0).powf(1.3);
            let raw = 0.40 + 1.05 * fall * flicker;
            let dither = BAYER[y % 4][x % 4] / 16.0 - 0.5;
            let lit = ((raw * levels + dither).round() / levels).max(0.0);
            let glow = fall.powi(3) * flicker;
            let base = scene.base[y * W + x];
            let warm = [1.0, 0.86 + 0.14 * (1.0 - fall), 0.62 + 0.38 * (1.0 - fall)];
            let i = (y * W + x) * 4;
            for ch in 0..3 {
                let halo = [0.28, 0.17, 0.05][ch] * glow;
                let v = (base[ch] * lit * warm[ch] + halo).clamp(0.0, 1.0);
                out[i + ch] = (v * 255.0) as u8;
            }
            out[i + 3] = 255;
        }
    }
    // Lantern itself: glowing glass and a flame that flickers between hot white and amber
    let hot = (t * 17.0).sin() > 0.0;
    let (ox, oy) = scene.lantern_origin;
    for (sy, row) in LANTERN.iter().enumerate() {
        for (sx, ch) in row.chars().enumerate() {
            let c = match ch {
                'K' => [0.10, 0.07, 0.05],
                'Y' => [1.0, 0.80 + 0.06 * flicker, 0.40],
                'F' => {
                    if hot {
                        [1.0, 0.97, 0.78]
                    } else {
                        [1.0, 0.70, 0.28]
                    }
                }
                _ => continue,
            };
            let x = ox + sx as i32;
            let y = oy + sy as i32;
            if x < 0 || y < 0 || x as usize >= W || y as usize >= H {
                continue;
            }
            let i = (y as usize * W + x as usize) * 4;
            for k in 0..3 {
                out[i + k] = (c[k].clamp(0.0, 1.0) * 255.0) as u8;
            }
        }
    }
}

#[derive(Resource, Default)]
pub struct SpiralIntroState {
    /// Set by `pub_portal` when the crew reaches the bottom of the bar steps.
    pub requested: bool,
    /// The stairwell scene is built and running.
    pub active: bool,
    t: f32,
    line: usize,
    line_t: f32,
    typed: f32,
    blip_cd: f32,
    fading: Option<f32>,
    image: Option<Handle<Image>>,
}

/// Still scene kept between frames (only the lighting is recomputed).
#[derive(Resource)]
struct SpiralCanvas(Scene8);

#[derive(Component)]
struct SpiralEntity;

#[derive(Component)]
struct SpiralSpeakerText;

#[derive(Component)]
struct SpiralBodyText;

#[derive(Component)]
struct SpiralFade;

pub struct SpiralIntroPlugin;

impl Plugin for SpiralIntroPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SpiralIntroState>()
            .add_systems(OnExit(GameState::PubPortalCutscene), cleanup_spiral_intro)
            .add_systems(
                Update,
                (start_spiral_intro, update_spiral_intro)
                    .chain()
                    .run_if(in_state(GameState::PubPortalCutscene))
                    .run_if(sim_running),
            );
    }
}

fn start_spiral_intro(
    mut commands: Commands,
    mut spiral: ResMut<SpiralIntroState>,
    mut images: ResMut<Assets<Image>>,
) {
    if !spiral.requested || spiral.active {
        return;
    }
    spiral.active = true;
    spiral.t = 0.0;
    spiral.line = 0;
    spiral.line_t = 0.0;
    spiral.typed = 0.0;
    spiral.fading = None;
    stop_voice();

    let scene = build_scene();
    let mut data = vec![0u8; W * H * 4];
    render_frame(&scene, 0.0, &mut data);
    let mut image = Image::new(
        Extent3d { width: W as u32, height: H as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::nearest();
    let image = images.add(image);
    spiral.image = Some(image.clone());
    commands.insert_resource(SpiralCanvas(scene));

    // --- UI: pixel screen (16:9, letterboxed), NES text box, fade ---
    let (spk, _, _, _) = SPIRAL_LINES[0];
    commands
        .spawn((
            SpiralEntity,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::BLACK),
            GlobalZIndex(60),
        ))
        .with_children(|root| {
            root.spawn((
                ImageNode::new(image),
                Node {
                    width: Val::Percent(100.0),
                    max_height: Val::Percent(100.0),
                    aspect_ratio: Some(W as f32 / H as f32),
                    ..default()
                },
            ));
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(4.0),
                    right: Val::Percent(4.0),
                    bottom: Val::Percent(4.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(6.0),
                    padding: UiRect::axes(Val::Px(18.0), Val::Px(14.0)),
                    border: UiRect::all(Val::Px(4.0)),
                    min_height: Val::Px(96.0),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.02, 0.02, 0.06)),
                BorderColor(Color::WHITE),
            ))
            .with_children(|tb| {
                tb.spawn((
                    SpiralSpeakerText,
                    Text::new(spk),
                    TextFont { font_size: 15.0, ..default() },
                    TextColor(Color::srgb(1.0, 0.86, 0.30)),
                ));
                tb.spawn((
                    SpiralBodyText,
                    Text::new(""),
                    TextFont { font_size: 18.0, ..default() },
                    TextColor(Color::WHITE),
                ));
            });
            root.spawn((
                SpiralFade,
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(Color::NONE),
            ));
        });

    play_chiptune_music();
    let (_, line, voice, _) = SPIRAL_LINES[0];
    speak_voice(line, voice);
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_spiral_intro(
    time: Res<Time>,
    mut stats: ResMut<crate::state::PlayerStats>,
    mut spiral: ResMut<SpiralIntroState>,
    canvas: Option<Res<SpiralCanvas>>,
    mut images: ResMut<Assets<Image>>,
    mut next_state: SceneTransition,
    mut spk_q: Query<&mut Text, (With<SpiralSpeakerText>, Without<SpiralBodyText>)>,
    mut body_q: Query<&mut Text, (With<SpiralBodyText>, Without<SpiralSpeakerText>)>,
    mut fade_q: Query<&mut BackgroundColor, With<SpiralFade>>,
) {
    if !spiral.active {
        return;
    }
    let dt = time.delta_secs().min(0.05);
    spiral.t += dt;
    spiral.line_t += dt;
    let t = spiral.t;

    if crate::skip::skipping() {
        // The sage greets the crew at the bottom of the stairs (`casino_intro.rs`)
        stats.casino_intro_pending = true;
        next_state.set(GameState::CasinoPlay);
        return;
    }

    // --- Flickering lantern light: relight the still scene into the image ---
    if let (Some(canvas), Some(handle)) = (canvas.as_ref(), spiral.image.as_ref()) {
        if let Some(img) = images.get_mut(handle) {
            render_frame(&canvas.0, t, &mut img.data);
        }
    }

    // --- Typewriter text box with NES blips ---
    let (_, line, _, min_t) = SPIRAL_LINES[spiral.line];
    let total_chars = line.chars().count();
    let before = spiral.typed as usize;
    spiral.typed = (spiral.typed + TYPE_CPS * dt).min(total_chars as f32);
    let shown = spiral.typed as usize;
    if shown != before {
        spiral.blip_cd -= dt;
        let ch = line.chars().nth(shown.saturating_sub(1)).unwrap_or(' ');
        if spiral.blip_cd <= 0.0 && !ch.is_whitespace() {
            play_sfx("text_blip");
            spiral.blip_cd = 0.06;
        }
        if let Ok(mut body) = body_q.get_single_mut() {
            body.0 = line.chars().take(shown).collect();
        }
    }
    let typed_done = shown >= total_chars;
    if spiral.fading.is_none()
        && typed_done
        && spiral.line_t >= min_t
        && (!is_voice_speaking() || spiral.line_t >= 18.0)
    {
        if spiral.line + 1 < SPIRAL_LINES.len() {
            spiral.line += 1;
            spiral.line_t = 0.0;
            spiral.typed = 0.0;
            let (spk, next_line, voice, _) = SPIRAL_LINES[spiral.line];
            speak_voice(next_line, voice);
            if let Ok(mut s) = spk_q.get_single_mut() {
                s.0 = spk.to_string();
            }
            if let Ok(mut body) = body_q.get_single_mut() {
                body.0.clear();
            }
        } else {
            spiral.fading = Some(0.0);
        }
    }
    if let Some(f) = spiral.fading {
        let f = f + dt;
        spiral.fading = Some(f);
        if let Ok(mut bg) = fade_q.get_single_mut() {
            bg.0 = Color::srgba(0.0, 0.0, 0.0, (f / FADE_SECS).clamp(0.0, 1.0));
        }
        if f >= FADE_SECS {
            // The sage greets the crew at the bottom of the stairs (`casino_intro.rs`)
        stats.casino_intro_pending = true;
        next_state.set(GameState::CasinoPlay);
        }
    }
}

fn cleanup_spiral_intro(
    mut commands: Commands,
    mut spiral: ResMut<SpiralIntroState>,
    q: Query<Entity, With<SpiralEntity>>,
) {
    for e in &q {
        commands.entity(e).despawn_recursive();
    }
    if spiral.active {
        stop_voice();
    }
    commands.remove_resource::<SpiralCanvas>();
    *spiral = SpiralIntroState::default();
}
