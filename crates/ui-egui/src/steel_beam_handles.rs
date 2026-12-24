//! A steel beam's two points in the view: the start yellow, the end pink. They are clicked to
//! place a new beam, and dragged while its dialog is open or while the beam is selected. A point
//! snaps to corners, sketch points and other beams' points under the pointer; elsewhere it moves
//! level with where it is, or upright when the view looks along the ground.

use cad_values::{Plane, Vec3};
use egui::{Color32, Pos2, Sense, Stroke, vec2};
use serde_json::json;
use solidcraft_engine::Sel;
use solidcraft_engine::doc::FeatureKind;
use solidcraft_engine::doc::steel_beam::POINT_COLORS;
use solidcraft_engine::geom::prelude::*;

use crate::SolveApp;
use crate::dialogs::Kind;
use crate::dialogs_steel_beam::Beam;
use crate::viewport::{Hit, Proj};

/// A point's radius, in screen points.
const RADIUS: f32 = 6.0;
/// How near the pointer another beam's point is snapped to, in screen points.
const SNAP: f64 = 10.0;
/// The view looks along the ground when the sine of its slope is under this.
const FLAT_VIEW: f64 = 0.17;
/// The most selected beams whose points are shown.
const MAX_SHOWN: usize = 50;

/// A point being dragged on a beam of the design (`None`: the open dialog's).
#[derive(Clone, Copy, Debug)]
pub struct Drag {
    feature: Option<u64>,
    end: usize,
    to: Vec3,
}

/// The open dialog's beam.
fn in_dialog(app: &SolveApp) -> Option<&Beam> {
    match app.dialog.as_ref().map(|d| &d.kind) {
        Some(Kind::SteelBeam(b)) => Some(b),
        _ => None,
    }
}

/// The beam feature `id` made, as its form reads it.
fn saved(app: &SolveApp, id: u64) -> Option<Beam> {
    let f = app.session.doc.feature(id).filter(|f| !f.suppressed)?;
    let FeatureKind::SteelBeam { beam } = &f.kind else { return None };
    Some(Beam::of_saved(app, beam, &crate::dialogs::feature_frame(&app.session, f.component)))
}

/// The feature that made `body`, from the world on screen: asked for every frame, so it must not
/// place the design again while a joint is dragged.
fn made_by(app: &SolveApp, body: &str) -> Option<u64> {
    crate::open_meshing::shown_world(app).body(body).map(|b| b.feature)
}

/// The selected beams, while nothing else is going on in the view.
fn selected(app: &SolveApp) -> Vec<(u64, Beam)> {
    if app.dialog.is_some() || app.tool.is_some() || app.session.active_sketch.is_some() {
        return Vec::new();
    }
    let mut out: Vec<(u64, Beam)> = Vec::new();
    for sel in app.session.selection.iter().take(MAX_SHOWN) {
        let (Sel::Body { name } | Sel::Face { body: name, .. }) = sel else { continue };
        if let Some(id) = made_by(app, name)
            && !out.iter().any(|(other, _)| *other == id)
            && let Some(beam) = saved(app, id)
        {
            out.push((id, beam));
        }
    }
    out
}

/// Another beam's point under the pointer, or a corner or sketch point; not one of beam `own`.
fn snapped(app: &SolveApp, proj: &Proj, pos: Pos2, own: Option<u64>) -> Option<Vec3> {
    let screen = |p: Pos2| [f64::from(p.x), f64::from(p.y)];
    let mut points: Vec<([f64; 2], Vec3)> = Vec::new();
    for f in app.session.doc.features.iter().filter(|f| Some(f.id) != own && matches!(f.kind, FeatureKind::SteelBeam { .. })) {
        let Some(beam) = saved(app, f.id) else { continue };
        for at in [0, 1].into_iter().filter_map(|end| beam.point(app, end)) {
            points.extend(proj.to_screen(at).map(|s| (screen(s), at)));
        }
    }
    let near = cad_geom::dimension::nearest_within(points.iter().map(|(s, _)| *s), screen(pos), SNAP);
    if let Some((_, at)) = near.and_then(|i| points.get(i)) {
        return Some(*at);
    }
    crate::viewport::pick_all(app, proj, pos).into_iter().find_map(|hit| match hit {
        Hit::Vertex { body, point } if !body.is_empty() && own.is_none_or(|id| made_by(app, &body) != Some(id)) => Some(point),
        Hit::SketchPoint { sketch, at, .. } => crate::canvas::profile_plane(app, sketch).map(|plane| plane.to_world(at)),
        _ => None,
    })
}

/// The level plane through `from`, or the upright one facing the view when it looks along the ground.
fn moving_plane(proj: &Proj, from: Vec3, pos: Pos2) -> Option<Plane> {
    let (_, d) = proj.ray(pos);
    let (x, y) = if d.z.abs() >= FLAT_VIEW {
        (Vec3::X, Vec3::Y)
    } else if d.x.abs() > d.y.abs() {
        (Vec3::Y, Vec3::Z)
    } else {
        (Vec3::Z, Vec3::X)
    };
    Plane::new(from, x, y)
}

/// Where the pointer puts a point that was at `from`: on what it snaps to, else on the moving
/// plane at a whole step of the grid.
fn pointed(app: &SolveApp, proj: &Proj, pos: Pos2, from: Vec3, own: Option<u64>) -> Option<Vec3> {
    if let Some(at) = snapped(app, proj, pos, own) {
        return Some(at);
    }
    let plane = moving_plane(proj, from, pos)?;
    let (origin, direction) = proj.ray(pos);
    let local = plane.to_local(plane.intersect_ray(origin, direction)?);
    let step = crate::canvas::snap_step(app.cam.half_height(), crate::canvas::grid_draw_context(app, proj));
    // From the world's origin, so that points placed one by one line up.
    let base = plane.to_local(Vec3::ZERO);
    let whole = |v: f64, base: f64| if step > 0.0 { ((v - base) / step).round() * step + base } else { v };
    let at = plane.to_world(cad_values::Vec2::new(whole(local.x, base.x), whole(local.y, base.y)));
    (at.x.is_finite() && at.y.is_finite() && at.z.is_finite()).then_some(at)
}

/// A click in the view while a new beam's points are being placed. True when it was taken.
pub fn click(app: &mut SolveApp, proj: &Proj, pos: Pos2) -> bool {
    let Some(beam) = in_dialog(app).filter(|b| b.placed < 2) else { return false };
    let end = beam.placed;
    let from = if end == 0 { Vec3::ZERO } else { beam.point(app, 0).unwrap_or(Vec3::ZERO) };
    let Some(at) = pointed(app, proj, pos, from, None) else { return true };
    if end == 1 && at.dist(from) < 1e-6 {
        return true;
    }
    set(app, end, at);
    if let Some(Kind::SteelBeam(b)) = app.dialog.as_mut().map(|d| &mut d.kind) {
        b.placed = end + 1;
    }
    true
}

/// Moves the open dialog's point `end`.
fn set(app: &mut SolveApp, end: usize, at: Vec3) {
    let Some(mut dialog) = app.dialog.take() else { return };
    if let Kind::SteelBeam(b) = &mut dialog.kind {
        b.set_point(app, end, at);
    }
    app.dialog = Some(dialog);
}

/// Keeps a selected beam's dragged point, as one undo step.
fn keep(app: &mut SolveApp, id: u64, end: usize, at: Vec3) {
    let Some(mut beam) = saved(app, id) else { return };
    beam.set_point(app, end, at);
    let _ = app.run("timeline.redefine", json!({"feature": id, "command": "frame.beam", "params": beam.params()}));
}

fn colour(end: usize) -> Color32 {
    crate::theme::model_color(POINT_COLORS.get(end).copied().unwrap_or([255, 255, 255]))
}

/// Draws the points and runs a drag on them. `camera_drag`: the view is being navigated by the
/// primary button, which then belongs to it.
pub fn show(app: &mut SolveApp, ui: &mut egui::Ui, proj: &Proj, camera_drag: Option<egui::Id>) {
    let dialog = in_dialog(app).map(|b| (b.placed, [b.point(app, 0), b.point(app, 1)]));
    let beams: Vec<(Option<u64>, [Option<Vec3>; 2])> = match dialog {
        Some((placed, [start, end])) => vec![(None, [start.filter(|_| placed > 0), end.filter(|_| placed > 1)])],
        None => selected(app).into_iter().map(|(id, b)| (Some(id), [b.point(app, 0), b.point(app, 1)])).collect(),
    };
    if camera_drag.is_some() || beams.is_empty() {
        app.viewport.beam_drag = None;
    }
    let painter = ui.painter().clone();
    let outline = Stroke::new(1.5, solidcraft_theme::Tokens::get().overlay);
    // The end of a new beam follows the pointer until it is clicked.
    let next = match dialog {
        Some((1, [Some(start), _])) if camera_drag.is_none() => {
            ui.input(|i| i.pointer.hover_pos()).filter(|p| proj.rect.contains(*p)).and_then(|p| pointed(app, proj, p, start, None))
        }
        _ => None,
    };
    for (feature, points) in beams {
        let shown: [Option<Vec3>; 2] = std::array::from_fn(|end| match app.viewport.beam_drag {
            Some(drag) if drag.feature == feature && drag.end == end => Some(drag.to),
            _ => points.get(end).copied().flatten().or(next.filter(|_| end == 1)),
        });
        let on_screen = shown.map(|p| p.and_then(|p| proj.to_screen(p)));
        if let [Some(a), Some(b)] = on_screen {
            painter.line_segment([a, b], Stroke::new(1.5, colour(1)));
        }
        for (end, at) in on_screen.into_iter().enumerate() {
            let Some(at) = at else { continue };
            painter.circle(at, RADIUS, colour(end), outline);
            let Some(from) = points.get(end).copied().flatten() else { continue };
            let rect = egui::Rect::from_center_size(at, vec2(RADIUS, RADIUS) * 3.0);
            let response = crate::motion::handle(ui, rect, egui::Id::unique(("sc_beam_point", feature, end)), Sense::drag());
            crate::scenario::publish_handle(if end == 0 { "beam:start" } else { "beam:end" }, at);
            if let Some(viewport) = camera_drag {
                // As for the other handles, a camera gesture that starts here stays the view's.
                if response.dragged_by(egui::PointerButton::Primary) {
                    ui.ctx().set_dragged_id(viewport);
                }
                continue;
            }
            let response = response.on_hover_cursor(egui::CursorIcon::Grab);
            if (response.dragged_by(egui::PointerButton::Primary) || response.drag_stopped_by(egui::PointerButton::Primary))
                && let Some(p) = response.interact_pointer_pos().or_else(|| ui.input(|i| i.pointer.latest_pos()))
                && let Some(to) = pointed(app, proj, p, from, feature)
            {
                app.viewport.beam_drag = Some(Drag { feature, end, to });
                if feature.is_none() {
                    set(app, end, to);
                }
            }
            if response.drag_stopped()
                && let Some(drag) = app.viewport.beam_drag.take()
                && let Some(id) = drag.feature
            {
                keep(app, id, drag.end, drag.to);
            }
        }
    }
}
