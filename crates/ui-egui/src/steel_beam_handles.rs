//! A steel beam's two points in the view: the start yellow, the end pink. They are clicked to
//! place a new beam, and dragged while its dialog is open or while the beam is selected. On a
//! corner, a sketch point or where two sketch lines cross, a point attaches itself and follows
//! from then on (a ring shows it); it also snaps to other beams' points. Elsewhere it is free and
//! moves level with where it is, or upright when the view looks along the ground. A click on a
//! sketch line or arc instead of a start point runs the beam along it.

use cad_values::{Plane, Vec3};
use egui::{Color32, Pos2, Sense, Stroke, vec2};
use serde_json::{Value, json};
use solidcraft_engine::Sel;
use solidcraft_engine::doc::FeatureKind;
use solidcraft_engine::doc::construct::GeoRef;
use solidcraft_engine::doc::steel_beam::{Attach, POINT_COLORS};
use solidcraft_engine::geom::prelude::*;

use crate::SolveApp;
use crate::dialogs::Kind;
use crate::dialogs_steel_beam::Beam;
use crate::viewport::{Hit, Proj};

/// A point's radius, in screen points.
const RADIUS: f32 = 6.0;
/// How near the pointer another beam's point is snapped to, in screen points.
const SNAP: f64 = 10.0;
/// How far a point is dragged before it moves, in screen points: a click leaves it attached.
const STILL: f32 = 4.0;
/// How far the ring of an attached point is outside the point, in screen points.
const RING: f32 = 4.0;
/// The view looks along the ground when the sine of its slope is under this.
const FLAT_VIEW: f64 = 0.17;
/// The most selected beams whose points are shown.
const MAX_SHOWN: usize = 50;

/// A point being dragged on a beam of the design (`None`: the open dialog's).
#[derive(Clone, Debug)]
pub struct Drag {
    feature: Option<u64>,
    end: usize,
    to: Place,
}

/// Where a point is put, and what it is attached to there, as `frame.beam` takes it.
#[derive(Clone, Debug)]
struct Place {
    at: Vec3,
    to: Option<Value>,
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
    Some(Beam::of_saved(app, beam, &crate::dialogs::feature_frame(&app.session, f.component), f))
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

/// What a pick under the pointer attaches a point to: a corner, a sketch point or a construction
/// point; not one of beam `own`.
fn attachment(app: &SolveApp, hit: &Hit, own: Option<u64>) -> Option<Place> {
    let sketch_point = |sketch: &u64, id: &String| Some(json!({"point": {"sketch": sketch, "point": id}}));
    match hit {
        Hit::Vertex { body, point } if !body.is_empty() && own.is_none_or(|id| made_by(app, body) != Some(id)) => {
            Some(Place { at: *point, to: Some(json!({"point": {"vertex": [point.x, point.y, point.z], "body": body}})) })
        }
        Hit::SketchPoint { sketch, id, at } => {
            crate::canvas::profile_plane(app, *sketch).map(|plane| Place { at: plane.to_world(*at), to: sketch_point(sketch, id) })
        }
        Hit::SketchPoint3d { sketch, id, at } => Some(Place { at: *at, to: sketch_point(sketch, id) }),
        Hit::ConstructionPoint { feature: Some(feature), .. } => {
            let at = resolved(app, &Attach::Point { at: GeoRef::ConstructPoint { feature: (*feature).into() } })?;
            Some(Place { at, to: Some(json!({"point": {"construct_point": feature.to_string()}})) })
        }
        _ => None,
    }
}

/// Where a point of a beam in the active component would be, attached to `to`; in the world.
fn resolved(app: &SolveApp, to: &Attach) -> Option<Vec3> {
    let s = &app.session;
    let at = solidcraft_engine::doc::steel_beam::attached_at(&s.doc, &s.model.state(), s.active_component, to).ok()?;
    Some(solidcraft_engine::doc::apply_point(&crate::dialogs::feature_frame(s, s.active_component), at))
}

fn on_screen(proj: &Proj, at: Vec3) -> Option<[f64; 2]> {
    proj.to_screen(at).map(|p| [f64::from(p.x), f64::from(p.y)])
}

/// Which of `points` is nearest the pointer on screen, no farther than `within`.
fn nearest(proj: &Proj, points: &[Vec3], pos: Pos2, within: f64) -> Option<usize> {
    let shown: Vec<(usize, [f64; 2])> = points.iter().enumerate().filter_map(|(i, at)| Some((i, on_screen(proj, *at)?))).collect();
    let found = cad_geom::dimension::nearest_within(shown.iter().map(|(_, p)| *p), [f64::from(pos.x), f64::from(pos.y)], within)?;
    shown.get(found).map(|(i, _)| *i)
}

/// Where two of the straight sketch lines under the pointer cross.
fn crossing(app: &SolveApp, proj: &Proj, hits: &[Hit], pos: Pos2) -> Option<Place> {
    let mut lines = hits.iter().filter_map(|h| match h {
        Hit::SketchCurve { sketch, id, straight: true, .. } => Some((*sketch, id)),
        _ => None,
    });
    let (a, b) = (lines.next()?, lines.next()?);
    let line = |(sketch, curve): (u64, &String)| GeoRef::SketchCurve { sketch, curve: curve.clone() };
    let at = resolved(app, &Attach::Crossing { a: line(a), b: line(b) })?;
    nearest(proj, &[at], pos, SNAP)?;
    let pick = |(sketch, curve): (u64, &String)| json!({"sketch": sketch, "curve": curve});
    Some(Place { at, to: Some(json!({"crossing": [pick(a), pick(b)]})) })
}

/// The crossing of an axis grid's lines under the pointer; one of a grid that is not magnetic is
/// only a place.
fn grid_crossing(app: &SolveApp, proj: &Proj, pos: Pos2) -> Option<Place> {
    let grids = crate::axis_grid_view::shown(app, &app.session);
    let all: Vec<_> = grids.iter().flat_map(|(id, grid)| grid.crossings().map(move |c| (*id, grid.magnetic, c))).collect();
    let places: Vec<Vec3> = all.iter().map(|(_, _, (_, at))| *at).collect();
    let (id, magnetic, ([x, y, z], at)) = all.get(nearest(proj, &places, pos, SNAP)?)?;
    Some(Place { at: *at, to: magnetic.then(|| json!({"grid": {"grid": id, "x": x, "y": y, "z": z}})) })
}

/// A corner, sketch point or crossing under the pointer, else another beam's point, which shares
/// what it is attached to; not one of beam `own`.
fn snapped(app: &SolveApp, proj: &Proj, pos: Pos2, own: Option<u64>) -> Option<Place> {
    let hits = crate::viewport::pick_all_with_points(app, proj, pos);
    if let Some(place) =
        hits.iter().find_map(|hit| attachment(app, hit, own)).or_else(|| crossing(app, proj, &hits, pos)).or_else(|| grid_crossing(app, proj, pos))
    {
        return Some(place);
    }
    let mut points: Vec<(Vec3, Option<Value>)> = Vec::new();
    for f in app.session.doc.features.iter().filter(|f| Some(f.id) != own && matches!(f.kind, FeatureKind::SteelBeam { .. })) {
        let Some(beam) = saved(app, f.id) else { continue };
        points.extend([0, 1].into_iter().filter_map(|end| Some((beam.point(app, end)?, beam.attached.get(end).cloned().flatten()))));
    }
    let places: Vec<Vec3> = points.iter().map(|(at, _)| *at).collect();
    let (at, to) = points.swap_remove(nearest(proj, &places, pos, SNAP)?);
    Some(Place { at, to })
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
/// plane (`on` when it must stay on one) at a whole step of the grid.
fn pointed(app: &SolveApp, proj: &Proj, pos: Pos2, from: Vec3, own: Option<u64>, on: Option<Plane>) -> Option<Place> {
    if let Some(place) = snapped(app, proj, pos, own) {
        return Some(place);
    }
    let plane = on.or_else(|| moving_plane(proj, from, pos))?;
    let (origin, direction) = proj.ray(pos);
    let local = plane.to_local(plane.intersect_ray(origin, direction)?);
    let step = crate::canvas::snap_step(app.cam.half_height(), crate::canvas::grid_draw_context(app, proj));
    // From the world's origin, so that points placed one by one line up.
    let base = plane.to_local(Vec3::ZERO);
    let whole = |v: f64, base: f64| if step > 0.0 { ((v - base) / step).round() * step + base } else { v };
    let at = plane.to_world(cad_values::Vec2::new(whole(local.x, base.x), whole(local.y, base.y)));
    (at.x.is_finite() && at.y.is_finite() && at.z.is_finite()).then_some(Place { at, to: None })
}

/// The sketch curve under the pointer when no point is, and whether the pointer is nearer its end.
fn curve_under(app: &SolveApp, proj: &Proj, pos: Pos2) -> Option<(u64, String, bool)> {
    let hits = crate::viewport::pick_all_with_points(app, proj, pos);
    if hits.iter().any(|h| attachment(app, h, None).is_some()) || crossing(app, proj, &hits, pos).is_some() {
        return None;
    }
    let (sketch, id) = hits.into_iter().find_map(|h| match h {
        Hit::SketchCurve { sketch, id, .. } => Some((sketch, id)),
        _ => None,
    })?;
    let mut one = Beam::default();
    one.toggle_curve(sketch, &id, false);
    let (ends, _) = one.along_ends(app)?;
    Some((sketch, id, nearest(proj, &ends, pos, f64::INFINITY) == Some(1)))
}

/// The open dialog's beam changed by `f`.
fn change(app: &mut SolveApp, f: impl FnOnce(&SolveApp, &mut Beam)) {
    let Some(mut dialog) = app.dialog.take() else { return };
    if let Kind::SteelBeam(b) = &mut dialog.kind {
        f(app, b);
    }
    app.dialog = Some(dialog);
}

/// A click in the view while a new beam's points are being placed, or on a further curve for a
/// beam along curves. True when it was taken.
pub fn click(app: &mut SolveApp, proj: &Proj, pos: Pos2) -> bool {
    let Some(beam) = in_dialog(app) else { return false };
    if beam.placed == 0 || beam.along.is_some() {
        let along = beam.along.is_some();
        if let Some((sketch, id, from_end)) = curve_under(app, proj, pos) {
            change(app, |_, b| b.toggle_curve(sketch, &id, from_end));
            return true;
        }
        if along {
            return false;
        }
    }
    let Some(beam) = in_dialog(app).filter(|b| b.placed < 2) else { return false };
    let end = beam.placed;
    let from = if end == 0 { Vec3::ZERO } else { beam.point(app, 0).unwrap_or(Vec3::ZERO) };
    let Some(place) = pointed(app, proj, pos, from, None, None) else { return true };
    if end == 1 && place.at.dist(from) < 1e-6 {
        return true;
    }
    change(app, |app, b| {
        b.place(app, end, place.at, place.to);
        b.placed = end + 1;
    });
    true
}

/// Moves the open dialog's point `end`. A beam along one line lets go of it, its other point
/// staying where it is.
fn set(app: &mut SolveApp, end: usize, place: Place) {
    change(app, |app, b| {
        if let Some((ends, _)) = b.along_ends(app) {
            for (i, at) in ends.into_iter().enumerate() {
                b.set_point(app, i, at);
            }
        }
        b.place(app, end, place.at, place.to);
    });
}

/// The sketch point that moves point `end` of a beam bent along curves, with its sketch's plane.
fn sketch_point(app: &SolveApp, id: u64, end: usize) -> Option<(u64, String, Plane)> {
    let f = app.session.doc.feature(id)?;
    let (sketch, points) = solidcraft_engine::doc::steel_beam::sketch_ends(f, &app.session.model.state_before(id))?;
    Some((sketch, points.into_iter().nth(end)??, crate::canvas::profile_plane(app, sketch)?))
}

/// Keeps a selected beam's dragged point, as one undo step.
fn keep(app: &mut SolveApp, id: u64, end: usize, place: Place) {
    let Some(mut beam) = saved(app, id) else { return };
    if bent(app, id) {
        // The beam follows its sketch, so its sketch's point is what moves.
        if let Some((sketch, point, plane)) = sketch_point(app, id, end) {
            let to = plane.to_local(place.at);
            let _ = app.run("sketch.move_point", json!({"sketch": sketch, "point": point, "to": [to.x, to.y]}));
        }
        return;
    }
    beam.place(app, end, place.at, place.to);
    let _ = app.run("timeline.redefine", json!({"feature": id, "command": "frame.beam", "params": beam.params()}));
}

/// Whether beam `id` runs along more than one straight line: its shape is its sketch's.
fn bent(app: &SolveApp, id: u64) -> bool {
    let s = &app.session;
    let Some(f) = s.doc.feature(id) else { return false };
    let FeatureKind::SteelBeam { beam } = &f.kind else { return false };
    beam.along.as_ref().is_some_and(|along| {
        !solidcraft_engine::doc::steel_beam::along_ends(&s.doc, &s.model.state_before(id), f.component, along).is_ok_and(|(_, straight)| straight)
    })
}

fn colour(end: usize) -> Color32 {
    crate::theme::model_color(POINT_COLORS.get(end).copied().unwrap_or([255, 255, 255]))
}

/// A beam's points as they are drawn.
struct Shown {
    feature: Option<u64>,
    points: [Option<Vec3>; 2],
    attached: [bool; 2],
    /// The points can be dragged.
    moves: bool,
    /// The line between the points is the beam's.
    straight: bool,
}

fn shown(app: &SolveApp) -> Vec<Shown> {
    let Some(b) = in_dialog(app) else {
        let draw = |(id, b): (u64, Beam)| {
            let bent = b.along.is_some() && bent(app, id);
            let points = [0, 1].map(|end| b.point(app, end));
            let moves = !bent || [0, 1].into_iter().any(|end| sketch_point(app, id, end).is_some());
            Shown { feature: Some(id), points, attached: [0, 1].map(|end| b.follows(end)), moves, straight: !bent }
        };
        return selected(app).into_iter().map(draw).collect();
    };
    if let Some(along) = b.along.as_ref().filter(|a| !a.joined && a.curves.len() > 1) {
        // A beam each: every curve shows its own points, which stay on it.
        let each = |curve: &String| {
            let mut one = Beam::default();
            one.toggle_curve(along.sketch, curve, along.reversed);
            let (ends, straight) = one.along_ends(app)?;
            Some(Shown { feature: None, points: ends.map(Some), attached: [true, true], moves: false, straight })
        };
        return along.curves.iter().filter_map(each).collect();
    }
    if b.along.is_some() {
        let ends = b.along_ends(app);
        let straight = ends.is_some_and(|(_, straight)| straight);
        let points = ends.map_or([None, None], |(ends, _)| ends.map(Some));
        return vec![Shown { feature: None, points, attached: [true, true], moves: straight, straight }];
    }
    let points = [0, 1].map(|end| b.point(app, end).filter(|_| b.placed > end));
    vec![Shown { feature: None, points, attached: [0, 1].map(|end| b.follows(end)), moves: true, straight: true }]
}

/// Draws the points and runs a drag on them. `camera_drag`: the view is being navigated by the
/// primary button, which then belongs to it.
pub fn show(app: &mut SolveApp, ui: &mut egui::Ui, proj: &Proj, camera_drag: Option<egui::Id>) {
    let beams = shown(app);
    if camera_drag.is_some() || beams.is_empty() {
        app.viewport.beam_drag = None;
    }
    let painter = ui.painter().clone();
    let outline = Stroke::new(1.5, solidcraft_theme::Tokens::get().overlay);
    // The end of a new beam follows the pointer until it is clicked.
    let next = match in_dialog(app).filter(|b| b.placed == 1 && camera_drag.is_none()).and_then(|b| b.point(app, 0)) {
        Some(start) => ui.input(|i| i.pointer.hover_pos()).filter(|p| proj.rect.contains(*p)).and_then(|p| pointed(app, proj, p, start, None, None)),
        None => None,
    };
    for beam in beams {
        let Shown { feature, points, attached, moves, straight } = beam;
        let drawn: [Option<(Vec3, bool)>; 2] = std::array::from_fn(|end| match &app.viewport.beam_drag {
            Some(drag) if drag.feature == feature && drag.end == end => Some((drag.to.at, drag.to.to.is_some())),
            _ => points
                .get(end)
                .copied()
                .flatten()
                .map(|at| (at, attached.get(end).copied().unwrap_or(false)))
                .or_else(|| next.as_ref().filter(|_| end == 1).map(|p| (p.at, p.to.is_some()))),
        });
        let on_screen = drawn.map(|p| p.and_then(|(at, tied)| Some((proj.to_screen(at)?, tied))));
        if let [Some((a, _)), Some((b, _))] = on_screen
            && straight
        {
            painter.line_segment([a, b], Stroke::new(1.5, colour(1)));
        }
        for (end, at) in on_screen.into_iter().enumerate() {
            let Some((at, tied)) = at else { continue };
            painter.circle(at, RADIUS, colour(end), outline);
            if tied {
                painter.circle_stroke(at, RADIUS + RING, Stroke::new(2.0, colour(end)));
            }
            let Some(from) = points.get(end).copied().flatten() else { continue };
            crate::scenario::publish_handle(if end == 0 { "beam:start" } else { "beam:end" }, at);
            if !moves {
                continue;
            }
            let rect = egui::Rect::from_center_size(at, vec2(RADIUS, RADIUS) * 3.0);
            let response = crate::motion::handle(ui, rect, egui::Id::unique(("sc_beam_point", feature, end)), Sense::drag());
            if let Some(viewport) = camera_drag {
                // As for the other handles, a camera gesture that starts here stays the view's.
                if response.dragged_by(egui::PointerButton::Primary) {
                    ui.ctx().set_dragged_id(viewport);
                }
                continue;
            }
            let response = response.on_hover_cursor(egui::CursorIcon::Grab);
            // A bent beam's point stays on its sketch.
            let on = feature.filter(|_| !straight).and_then(|id| sketch_point(app, id, end)).map(|(_, _, plane)| plane);
            let origin = ui.input(|i| i.pointer.press_origin());
            if (response.dragged_by(egui::PointerButton::Primary) || response.drag_stopped_by(egui::PointerButton::Primary))
                && let Some(p) = response.interact_pointer_pos().or_else(|| ui.input(|i| i.pointer.latest_pos()))
                && (app.viewport.beam_drag.is_some() || origin.is_none_or(|o| o.distance(p) >= STILL))
                && let Some(to) = pointed(app, proj, p, from, feature, on)
            {
                app.viewport.beam_drag = Some(Drag { feature, end, to: to.clone() });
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
