//! The small clipboard and tilted pin in Picker.xaml are stroked paths, not
//! characters from the icon font. The GDI fallback uses the same geometry.
use super::*;

pub(super) struct Glyphs {
    colors: Palette,
    pub logo: Pixels,
    pub pinned: Pixels,
    pub loose: Pixels,
}

pub(super) type Point = (f32, f32);
fn raster(paths: &[&[Point]], degrees: f32, width: f32, ink: u32, surface: u32) -> Pixels {
    let (sin, cos) = (-degrees.to_radians()).sin_cos();
    let mut bytes = Vec::with_capacity(48 * 48 * 4);
    for y in 0..48 {
        for x in 0..48 {
            let (dx, dy) = ((x as f32 + 0.5) / 3. - 8., (y as f32 + 0.5) / 3. - 8.);
            let (u, v) = (8. + dx * cos - dy * sin, 8. + dx * sin + dy * cos);
            let mut distance = 999f32;
            for path in paths {
                for edge in path.windows(2) {
                    let (a, b) = edge[0];
                    let (c, d) = (edge[1].0 - a, edge[1].1 - b);
                    let t = (((u - a) * c + (v - b) * d) / (c * c + d * d)).clamp(0., 1.);
                    distance = distance.min((u - a - t * c).powi(2) + (v - b - t * d).powi(2));
                }
            }
            let alpha = ((width * 0.5 - distance.sqrt()) * 3. + 0.5).clamp(0., 1.);
            for shift in [16, 8, 0] {
                let bg = ((surface >> shift) & 255u32) as f32;
                let fg = ((ink >> shift) & 255u32) as f32;
                bytes.push((bg + (fg - bg) * alpha).round() as u8);
            }
            bytes.push(255);
        }
    }
    Pixels {
        w: 48,
        h: 48,
        bytes,
    }
}
pub(super) const BOARD: &[&[Point]] = &[
    &[
        (4.5, 2.),
        (2.5, 2.),
        (2.5, 15.),
        (13.5, 15.),
        (13.5, 2.),
        (11.5, 2.),
    ],
    &[(5.5, 1.), (10.5, 1.), (10.5, 4.), (5.5, 4.), (5.5, 1.)],
    &[(5.5, 8.), (10.5, 8.)],
    &[(5.5, 11.), (8.5, 11.)],
];
pub(super) const PIN: &[&[Point]] = &[
    &[
        (4., 1.),
        (12., 1.),
        (11., 3.),
        (11., 7.),
        (13.5, 10.),
        (2.5, 10.),
        (5., 7.),
        (5., 3.),
        (4., 1.),
    ],
    &[(8., 10.), (8., 15.)],
];
impl Glyphs {
    fn new(colors: Palette) -> Self {
        Self {
            colors,
            logo: raster(BOARD, 0., 1.4, colors.on, colors.accent),
            pinned: raster(PIN, 0., 1.3, colors.on, colors.accent),
            loose: raster(PIN, 35., 1.3, colors.muted, colors.surface),
        }
    }
    pub fn get(slot: &mut Option<Self>, colors: Palette) -> &Self {
        if slot.as_ref().is_none_or(|g| g.colors != colors) {
            *slot = Some(Self::new(colors));
        }
        slot.as_ref().unwrap()
    }
}
