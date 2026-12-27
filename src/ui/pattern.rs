//! Optional patterns drawn faintly across the top bar, like the backgrounds
//! Word and Outlook offer. They are plain lines and dots in the highlight
//! colour, fading in from the left so the controls stay easy to read.

use eframe::egui::{self, pos2, Color32, Painter, Pos2, Rect, Shape, Stroke};

/// The stored names, in the order Settings lists them. "" means none.
pub const PATTERNS: [&str; 5] = ["circuit", "waves", "triangles", "dots", "rain"];

/// Small deterministic random numbers, so a pattern looks the same each frame.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// Where across the bar the pattern is strongest. Past it the pattern fades
/// again, so the volume and menu controls at the right stay clear.
const PEAK: f32 = 0.74;

/// How strongly to draw at `x`: nothing at the far left, full at `PEAK`,
/// faint again at the right edge.
fn fade(rect: Rect, x: f32) -> f32 {
    let t = ((x - rect.left()) / rect.width()).clamp(0.0, 1.0);
    if t <= PEAK {
        (t / PEAK).powf(1.6)
    } else {
        0.25 + 0.75 * ((1.0 - t) / (1.0 - PEAK)).powf(1.4)
    }
}

fn with_alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

/// Paints the pattern called `name` over `rect`. `strength` is the
/// opacity at the right-hand edge.
pub fn paint(painter: &Painter, rect: Rect, name: &str, color: Color32, strength: f32) {
    let painter = painter.with_clip_rect(painter.clip_rect().intersect(rect));
    let line =
        |x: f32, a: f32| Stroke::new(1.0_f32, with_alpha(color, a * fade(rect, x) * strength));
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut shapes: Vec<Shape> = Vec::new();
    match name {
        "circuit" => {
            // Traces that run across, bend at 45 degrees and end in a pad.
            let cell = 14.0;
            let rows = (rect.height() / cell) as i32 + 1;
            let mut x = rect.left() + rect.width() * 0.25;
            while x < rect.right() {
                let y0 = rect.top() + (rng.next() * rows as f32).floor() * cell + cell / 2.0;
                let run = cell * (2.0 + (rng.next() * 6.0).floor());
                let bend = cell * (1.0 + (rng.next() * 2.0).floor());
                let up = if rng.next() < 0.5 { -1.0 } else { 1.0 };
                let a = pos2(x, y0);
                let b = pos2(x + run, y0);
                let c = pos2(b.x + bend, y0 + up * bend);
                let d = pos2(c.x + run * 0.6, c.y);
                let stroke = line(x, 0.9);
                shapes.push(Shape::line(vec![a, b, c, d], stroke));
                shapes.push(Shape::circle_stroke(d, 2.5, stroke));
                shapes.push(Shape::circle_filled(a, 1.5, stroke.color));
                x += cell * (1.0 + rng.next() * 2.5);
            }
        }
        "waves" => {
            for i in 0..7 {
                let base = rect.top() + rect.height() * (0.15 + 0.12 * i as f32);
                let amp = 4.0 + rng.next() * 8.0;
                let len = 120.0 + rng.next() * 160.0;
                let phase = rng.next() * std::f32::consts::TAU;
                let mut points: Vec<Pos2> = Vec::new();
                let mut x = rect.left() + rect.width() * 0.2;
                while x <= rect.right() + 6.0 {
                    let y = base + amp * (x / len * std::f32::consts::TAU + phase).sin();
                    points.push(pos2(x, y));
                    x += 6.0;
                }
                // One colour per curve, so fade by drawing in short pieces.
                for pair in points.windows(2) {
                    shapes.push(Shape::line_segment(
                        [pair[0], pair[1]],
                        line(pair[0].x, 0.8),
                    ));
                }
            }
        }
        "triangles" => {
            let side = 26.0;
            let h = side * 0.866;
            let mut row = 0;
            let mut y = rect.top() - h;
            while y < rect.bottom() {
                let shift = if row % 2 == 0 { 0.0 } else { side / 2.0 };
                let mut x = rect.left() + rect.width() * 0.3 - shift;
                while x < rect.right() {
                    let up = [
                        pos2(x, y + h),
                        pos2(x + side / 2.0, y),
                        pos2(x + side, y + h),
                    ];
                    let pick = rng.next();
                    let stroke = line(x, 0.7);
                    if pick < 0.12 {
                        shapes.push(Shape::convex_polygon(
                            up.to_vec(),
                            with_alpha(color, 0.25 * fade(rect, x) * strength),
                            Stroke::NONE,
                        ));
                    } else if pick < 0.55 {
                        shapes.push(Shape::closed_line(up.to_vec(), stroke));
                    }
                    x += side;
                }
                y += h;
                row += 1;
            }
        }
        "dots" => {
            // A halftone: dots that grow towards the right.
            let gap = 9.0;
            let mut y = rect.top() + gap / 2.0;
            let mut row = 0;
            while y < rect.bottom() {
                let mut x = rect.left() + if row % 2 == 0 { 0.0 } else { gap / 2.0 };
                while x < rect.right() {
                    let f = fade(rect, x);
                    if f > 0.02 {
                        shapes.push(Shape::circle_filled(
                            pos2(x, y),
                            0.4 + 1.2 * f,
                            with_alpha(color, (0.35 + 0.65 * f) * strength),
                        ));
                    }
                    x += gap;
                }
                y += gap;
                row += 1;
            }
        }
        "rain" => {
            // Short diagonal strokes of different lengths.
            let mut x = rect.left() + rect.width() * 0.2;
            while x < rect.right() {
                let y = rect.top() + rng.next() * rect.height();
                let len = 8.0 + rng.next() * 22.0;
                let a = pos2(x, y);
                let b = pos2(x - len * 0.35, y + len);
                shapes.push(Shape::line_segment([a, b], line(x, 0.8)));
                x += 4.0 + rng.next() * 6.0;
            }
        }
        _ => {}
    }
    painter.extend(shapes);
}

/// The pattern as a small preview, for the Settings list.
pub fn preview(ui: &mut egui::Ui, name: &str, color: Color32, selected: bool) -> egui::Response {
    let size = egui::vec2(78.0, 34.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let pal = super::palette(ui);
    let radius = egui::CornerRadius::same(pal.radius);
    ui.painter().rect_filled(rect, radius, pal.header);
    if name.is_empty() {
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            super::t("settings.pattern_none"),
            egui::TextStyle::Small.resolve(ui.style()),
            pal.text_muted,
        );
    } else {
        // Show the right-hand end, where the pattern is strongest: paint it
        // over a wider area that ends here, clipped to the preview.
        let inner = rect.shrink(2.0);
        let wide = Rect::from_min_max(
            pos2(inner.right() - inner.width() * 3.0, inner.top()),
            inner.max,
        );
        paint(&ui.painter().with_clip_rect(inner), wide, name, color, 0.9);
    }
    let stroke = if selected {
        Stroke::new(2.0_f32, pal.accent)
    } else if resp.hovered() {
        Stroke::new(1.0_f32, pal.text_muted)
    } else {
        Stroke::new(1.0_f32, pal.border)
    };
    ui.painter()
        .rect_stroke(rect, radius, stroke, egui::StrokeKind::Inside);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
