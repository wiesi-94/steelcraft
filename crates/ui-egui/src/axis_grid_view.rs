//! An axis grid in the view: its lines go into the scene, its labels are painted over it in
//! circles at the ends of the lowest level's lines, and each level's beside the upright.

use cad_values::Vec3;
use egui::{Align2, FontId, Stroke};
use solidcraft_engine::Session;
use solidcraft_engine::doc::axis_grid::Placed;

use crate::SolveApp;
use crate::dialogs::Kind;
use crate::viewport::Proj;

/// A label's text size, in screen points.
const TEXT: f32 = 12.0;
/// The space between a label and its circle, in screen points.
const PAD: f32 = 4.0;

/// The grid of the open dialog, as it is typed.
fn in_dialog(app: &SolveApp) -> Option<Placed> {
    let dialog = app.dialog.as_ref()?;
    let Kind::AxisGrid(form) = &dialog.kind else { return None };
    form.placed(app, &crate::dialogs::feature_frame(&app.session, app.session.active_component))
}

/// The feature the open Axis Grid dialog edits: the dialog's grid is shown in its place.
fn edited(app: &SolveApp) -> Option<u64> {
    let dialog = app.dialog.as_ref().filter(|d| matches!(d.kind, Kind::AxisGrid(_)))?;
    dialog.editing.map(|(id, _)| id)
}

/// The grids shown, read from `s`: the open preview's session, or the design's.
pub(crate) fn shown(app: &SolveApp, s: &Session) -> Vec<(u64, Placed)> {
    let shows =
        |id: u64, name: &str| s.doc.feature(id).is_some_and(|f| !f.suppressed) && edited(app) != Some(id) && app.session.construction_visible(name);
    solidcraft_engine::view::axis_grids(s).into_iter().filter(|(id, name, _)| shows(*id, name)).map(|(id, _, grid)| (id, grid)).collect()
}

/// The box round the shown grids; empty without one.
pub(crate) fn bounds(app: &SolveApp) -> solidcraft_engine::geom::Aabb3 {
    let mut all = solidcraft_engine::geom::Aabb3::EMPTY;
    for (_, grid) in shown(app, &app.session) {
        for line in grid.lines() {
            all.add(line.a);
            all.add(line.b);
        }
    }
    all
}

/// Paints the labels of `grids`, and the whole grid of an open Axis Grid dialog.
pub(crate) fn labels(app: &SolveApp, ui: &egui::Ui, proj: &Proj, mut grids: Vec<(u64, Placed)>) {
    if let Some(grid) = in_dialog(app) {
        for line in grid.lines() {
            if let (Some(a), Some(b)) = (proj.to_screen(line.a), proj.to_screen(line.b)) {
                ui.painter().line_segment([a, b], Stroke::new(1.5, crate::theme::model_color(grid.color)));
            }
        }
        grids.push((0, grid));
    }
    let painter = ui.painter();
    let tokens = solidcraft_theme::Tokens::get();
    let circled = |at: Vec3, away: Vec3, text: &str, color: [u8; 3]| {
        let (Some(at), Some(inner)) = (proj.to_screen(at), proj.to_screen(away)) else { return };
        let galley = painter.layout_no_wrap(text.to_string(), FontId::proportional(TEXT), tokens.text);
        let radius = galley.size().length() / 2.0 + PAD;
        // Beyond the line's end, so the circle touches it.
        let out = (at - inner).normalized() * radius;
        let centre = at + out;
        if !proj.rect.expand(radius).contains(centre) {
            return;
        }
        painter.circle(centre, radius, tokens.panel, Stroke::new(1.5, crate::theme::model_color(color)));
        painter.galley(centre - galley.size() / 2.0, galley, tokens.text);
    };
    for (_, grid) in &grids {
        for line in grid.lines().iter().filter(|l| l.level == 0) {
            if let Some(text) = grid.label(line) {
                circled(line.a, line.b, text, grid.color);
                circled(line.b, line.a, text, grid.color);
            }
        }
        for (text, at) in grid.levels() {
            if let Some(at) = proj.to_screen(at).filter(|p| proj.rect.contains(*p)) {
                painter.text(
                    at - egui::vec2(PAD, 0.0),
                    Align2::RIGHT_BOTTOM,
                    text,
                    FontId::proportional(TEXT),
                    crate::theme::model_color(grid.color),
                );
            }
        }
    }
}
