//! Icons drawn with vector shapes, so they stay sharp at any scale and need
//! no icon font or emoji.

use egui::{self, pos2, vec2, Color32, Pos2, Rect, Response, Sense, Shape, Stroke, Ui};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Play,
    Pause,
    Next,
    Previous,
    Shuffle,
    Repeat,
    RepeatOne,
    Heart,
    HeartFilled,
    Volume,
    VolumeMuted,
    Queue,
    Search,
    Plus,
    More,
    Album,
    Artist,
    Song,
    Recent,
    Chart,
    Playlist,
    Settings,
    Back,
    Speaker,
    Close,
    Down,
    Forward,
    Folder,
    Check,
    Download,
    Up,
    Sort,
}

fn p(r: Rect, x: f32, y: f32) -> Pos2 {
    pos2(r.left() + r.width() * x, r.top() + r.height() * y)
}

fn arrow_head(painter: &egui::Painter, tip: Pos2, dir: egui::Vec2, size: f32, color: Color32) {
    let d = dir.normalized();
    let n = vec2(-d.y, d.x);
    let base = tip - d * size;
    painter.add(Shape::convex_polygon(
        vec![tip, base + n * size * 0.7, base - n * size * 0.7],
        color,
        Stroke::NONE,
    ));
}

pub fn paint(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let w = rect.width().min(rect.height());
    let r = Rect::from_center_size(rect.center(), vec2(w, w));
    let stroke = Stroke::new((w / 11.0).max(1.4), color);
    match icon {
        Icon::Play => {
            // Centroid on the middle of the box, so it sits centred in circles.
            painter.add(Shape::convex_polygon(
                vec![p(r, 0.3, 0.14), p(r, 0.9, 0.5), p(r, 0.3, 0.86)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Pause => {
            // Snap both bars to whole pixels with the same width. At
            // fractional positions the edges are blended differently and
            // one bar looks fatter than the other.
            let ppp = painter.pixels_per_point();
            let snap = |v: f32| (v * ppp).round() / ppp;
            let bar = (w * 0.2 * ppp).round().max(1.0) / ppp;
            let top = snap(p(r, 0.0, 0.16).y);
            let bottom = snap(p(r, 0.0, 0.84).y);
            let cr = egui::CornerRadius::same((w * 0.06) as u8);
            for x in [0.22, 0.58] {
                let left = snap(p(r, x, 0.0).x);
                painter.rect_filled(
                    Rect::from_min_max(egui::pos2(left, top), egui::pos2(left + bar, bottom)),
                    cr,
                    color,
                );
            }
        }
        Icon::Next | Icon::Previous => {
            let flip = icon == Icon::Previous;
            let x = |v: f32| if flip { 1.0 - v } else { v };
            painter.add(Shape::convex_polygon(
                if flip {
                    vec![p(r, x(0.12), 0.2), p(r, x(0.12), 0.8), p(r, x(0.52), 0.5)]
                } else {
                    vec![p(r, 0.12, 0.2), p(r, 0.52, 0.5), p(r, 0.12, 0.8)]
                },
                color,
                Stroke::NONE,
            ));
            painter.add(Shape::convex_polygon(
                if flip {
                    vec![p(r, x(0.5), 0.2), p(r, x(0.5), 0.8), p(r, x(0.88), 0.5)]
                } else {
                    vec![p(r, 0.5, 0.2), p(r, 0.88, 0.5), p(r, 0.5, 0.8)]
                },
                color,
                Stroke::NONE,
            ));
        }
        Icon::Shuffle => {
            painter.line_segment([p(r, 0.12, 0.3), p(r, 0.34, 0.3)], stroke);
            painter.line_segment([p(r, 0.34, 0.3), p(r, 0.66, 0.7)], stroke);
            painter.line_segment([p(r, 0.66, 0.7), p(r, 0.8, 0.7)], stroke);
            painter.line_segment([p(r, 0.12, 0.7), p(r, 0.34, 0.7)], stroke);
            painter.line_segment([p(r, 0.34, 0.7), p(r, 0.66, 0.3)], stroke);
            painter.line_segment([p(r, 0.66, 0.3), p(r, 0.8, 0.3)], stroke);
            arrow_head(painter, p(r, 0.96, 0.3), vec2(1.0, 0.0), w * 0.24, color);
            arrow_head(painter, p(r, 0.96, 0.7), vec2(1.0, 0.0), w * 0.24, color);
        }
        Icon::Repeat | Icon::RepeatOne => {
            let pts_top = vec![p(r, 0.12, 0.62), p(r, 0.12, 0.26), p(r, 0.7, 0.26)];
            let pts_bot = vec![p(r, 0.88, 0.38), p(r, 0.88, 0.74), p(r, 0.3, 0.74)];
            painter.add(Shape::line(pts_top, stroke));
            painter.add(Shape::line(pts_bot, stroke));
            arrow_head(painter, p(r, 0.94, 0.26), vec2(1.0, 0.0), w * 0.26, color);
            arrow_head(painter, p(r, 0.06, 0.74), vec2(-1.0, 0.0), w * 0.26, color);
            if icon == Icon::RepeatOne {
                painter.text(
                    p(r, 0.5, 0.5),
                    egui::Align2::CENTER_CENTER,
                    "1",
                    egui::FontId::new(w * 0.42, egui::FontFamily::Name("strong".into())),
                    color,
                );
            }
        }
        Icon::Heart | Icon::HeartFilled => {
            // Two round lobes meeting in a point.
            let rad = 0.2;
            let (lc, rc) = ((0.31, 0.38), (0.69, 0.38));
            let mut pts = vec![p(r, 0.5, 0.86)];
            let lobe = |pts: &mut Vec<Pos2>, c: (f32, f32), from: f32, to: f32| {
                for i in 0..=14 {
                    let a = (from + (to - from) * i as f32 / 14.0).to_radians();
                    pts.push(p(r, c.0 + rad * a.cos(), c.1 - rad * a.sin()));
                }
            };
            lobe(&mut pts, lc, 222.0, 20.0);
            lobe(&mut pts, rc, 160.0, -42.0);
            if icon == Icon::HeartFilled {
                let c = p(r, 0.5, 0.5);
                let mut mesh = egui::Mesh::default();
                mesh.colored_vertex(c, color);
                for q in &pts {
                    mesh.colored_vertex(*q, color);
                }
                let n = pts.len() as u32;
                for i in 0..n {
                    mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
                }
                painter.add(Shape::mesh(mesh));
            } else {
                painter.add(Shape::closed_line(
                    pts,
                    Stroke::new(stroke.width * 0.9, color),
                ));
            }
        }
        Icon::Volume | Icon::VolumeMuted | Icon::Speaker => {
            painter.add(Shape::convex_polygon(
                vec![
                    p(r, 0.12, 0.38),
                    p(r, 0.3, 0.38),
                    p(r, 0.52, 0.18),
                    p(r, 0.52, 0.82),
                    p(r, 0.3, 0.62),
                    p(r, 0.12, 0.62),
                ],
                color,
                Stroke::NONE,
            ));
            if icon == Icon::VolumeMuted {
                painter.line_segment([p(r, 0.64, 0.38), p(r, 0.88, 0.62)], stroke);
                painter.line_segment([p(r, 0.88, 0.38), p(r, 0.64, 0.62)], stroke);
            } else {
                let arc = |rad: f32| {
                    let c = p(r, 0.5, 0.5);
                    (0..=10)
                        .map(|i| {
                            let a = -0.8 + 1.6 * i as f32 / 10.0;
                            c + vec2(a.cos(), a.sin()) * rad
                        })
                        .collect::<Vec<_>>()
                };
                painter.add(Shape::line(arc(w * 0.2), stroke));
                if icon == Icon::Volume {
                    painter.add(Shape::line(arc(w * 0.36), stroke));
                }
            }
        }
        Icon::Queue | Icon::Playlist => {
            for (i, y) in [0.28, 0.5, 0.72].iter().enumerate() {
                let x1 = if icon == Icon::Playlist && i == 2 {
                    0.5
                } else {
                    0.86
                };
                painter.line_segment([p(r, 0.14, *y), p(r, x1, *y)], stroke);
            }
            if icon == Icon::Playlist {
                painter.circle_filled(p(r, 0.74, 0.74), w * 0.1, color);
                painter.line_segment([p(r, 0.82, 0.74), p(r, 0.82, 0.48)], stroke);
            }
        }
        Icon::Search => {
            painter.circle_stroke(p(r, 0.43, 0.43), w * 0.24, stroke);
            painter.line_segment([p(r, 0.61, 0.61), p(r, 0.86, 0.86)], stroke);
        }
        Icon::Plus => {
            painter.line_segment([p(r, 0.5, 0.2), p(r, 0.5, 0.8)], stroke);
            painter.line_segment([p(r, 0.2, 0.5), p(r, 0.8, 0.5)], stroke);
        }
        Icon::Close => {
            painter.line_segment([p(r, 0.26, 0.26), p(r, 0.74, 0.74)], stroke);
            painter.line_segment([p(r, 0.74, 0.26), p(r, 0.26, 0.74)], stroke);
        }
        Icon::More => {
            for x in [0.25, 0.5, 0.75] {
                painter.circle_filled(p(r, x, 0.5), w * 0.07, color);
            }
        }
        Icon::Album => {
            painter.rect_stroke(
                Rect::from_min_max(p(r, 0.16, 0.16), p(r, 0.84, 0.84)),
                egui::CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.circle_stroke(p(r, 0.5, 0.5), w * 0.16, stroke);
        }
        Icon::Artist => {
            painter.circle_stroke(p(r, 0.5, 0.36), w * 0.17, stroke);
            let pts: Vec<Pos2> = (0..=12)
                .map(|i| {
                    let a = std::f32::consts::PI + std::f32::consts::PI * i as f32 / 12.0;
                    p(r, 0.5, 0.9) + vec2(a.cos() * w * 0.32, a.sin() * w * 0.3)
                })
                .collect();
            painter.add(Shape::line(pts, stroke));
        }
        Icon::Song => {
            painter.circle_filled(p(r, 0.36, 0.72), w * 0.12, color);
            painter.line_segment([p(r, 0.46, 0.72), p(r, 0.46, 0.18)], stroke);
            painter.line_segment([p(r, 0.46, 0.18), p(r, 0.76, 0.3)], stroke);
        }
        Icon::Recent => {
            painter.circle_stroke(p(r, 0.5, 0.5), w * 0.34, stroke);
            painter.line_segment([p(r, 0.5, 0.5), p(r, 0.5, 0.3)], stroke);
            painter.line_segment([p(r, 0.5, 0.5), p(r, 0.64, 0.58)], stroke);
        }
        Icon::Chart => {
            for (x, h) in [(0.24, 0.4), (0.5, 0.62), (0.76, 0.28)] {
                painter.line_segment(
                    [p(r, x, 0.82), p(r, x, 0.82 - h)],
                    Stroke::new(stroke.width * 1.6, color),
                );
            }
        }
        Icon::Settings => {
            for (y, k) in [(0.28, 0.66), (0.5, 0.34), (0.72, 0.58)] {
                painter.line_segment([p(r, 0.14, y), p(r, 0.86, y)], stroke);
                painter.circle_filled(p(r, k, y), w * 0.09, color);
            }
        }
        Icon::Forward => {
            painter.add(Shape::line(
                vec![p(r, 0.38, 0.2), p(r, 0.68, 0.5), p(r, 0.38, 0.8)],
                stroke,
            ));
        }
        Icon::Down => {
            painter.add(Shape::line(
                vec![p(r, 0.2, 0.36), p(r, 0.5, 0.66), p(r, 0.8, 0.36)],
                stroke,
            ));
        }
        Icon::Up => {
            painter.add(Shape::line(
                vec![p(r, 0.2, 0.64), p(r, 0.5, 0.34), p(r, 0.8, 0.64)],
                stroke,
            ));
        }
        Icon::Sort => {
            for (y, x1) in [(0.26, 0.88), (0.5, 0.66), (0.74, 0.44)] {
                painter.line_segment([p(r, 0.14, y), p(r, x1, y)], stroke);
            }
        }
        Icon::Check => {
            painter.add(Shape::line(
                vec![p(r, 0.18, 0.52), p(r, 0.42, 0.76), p(r, 0.84, 0.26)],
                stroke,
            ));
        }
        Icon::Folder => {
            painter.add(Shape::closed_line(
                vec![
                    p(r, 0.12, 0.22),
                    p(r, 0.42, 0.22),
                    p(r, 0.52, 0.34),
                    p(r, 0.88, 0.34),
                    p(r, 0.88, 0.8),
                    p(r, 0.12, 0.8),
                ],
                stroke,
            ));
        }
        Icon::Download => {
            // An arrow pointing down into a tray.
            painter.line_segment([p(r, 0.5, 0.14), p(r, 0.5, 0.6)], stroke);
            painter.add(Shape::line(
                vec![p(r, 0.3, 0.42), p(r, 0.5, 0.62), p(r, 0.7, 0.42)],
                stroke,
            ));
            painter.add(Shape::line(
                vec![
                    p(r, 0.16, 0.66),
                    p(r, 0.16, 0.86),
                    p(r, 0.84, 0.86),
                    p(r, 0.84, 0.66),
                ],
                stroke,
            ));
        }
        Icon::Back => {
            painter.add(Shape::line(
                vec![p(r, 0.62, 0.2), p(r, 0.32, 0.5), p(r, 0.62, 0.8)],
                stroke,
            ));
        }
    }
}

/// A square button showing an icon. `active` tints it with the accent colour.
pub fn button(ui: &mut Ui, icon: Icon, size: f32, active: bool, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let pal = super::palette(ui);
    if resp.hovered() {
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(pal.radius),
            pal.surface_hover,
        );
    }
    let color = if active {
        pal.accent
    } else if resp.hovered() {
        pal.text
    } else {
        pal.text_muted
    };
    paint(ui.painter(), rect.shrink(size * 0.24), icon, color);
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if tooltip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tooltip)
    }
}

/// The round play/pause button.
pub fn round_button(ui: &mut Ui, icon: Icon, size: f32, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let pal = super::palette(ui);
    let fill = if resp.hovered() { pal.accent } else { pal.text };
    ui.painter().circle_filled(rect.center(), size / 2.0, fill);
    let inner = rect.shrink(size * 0.3);
    paint(ui.painter(), inner, icon, pal.background);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tooltip)
}
