//! Axis Grid form. The places and labels are read and checked by `frame.grid`.

use cad_values::{Plane, Vec3};
use serde_json::{Map, Value, json};
use solidcraft_engine::doc::axis_grid::{Axis as SavedAxis, AxisGrid, DEFAULT_COLOR, Placed};
use solidcraft_engine::doc::expr::Kind as ValueKind;
use solidcraft_engine::doc::{Expr, FeatureKind, Mat};
use solidcraft_engine::geom::prelude::*;

use crate::SolveApp;
use crate::dialogs::tool_body::ToolBody;
use crate::dialogs::{Kind, shown_expr};
use crate::selection::SelInput;
use crate::tool_form::{Accessory, Content, Field};

/// The lines across one axis, as typed.
#[derive(Clone, Debug)]
pub struct Axis {
    pub places: String,
    pub labels: String,
    pub before: String,
    pub past: String,
}

#[derive(Clone, Debug)]
pub struct Grid {
    pub origin: [String; 3],
    /// The lines across x and y, and the levels.
    pub axes: [Axis; 3],
    pub color: [u8; 3],
    pub magnetic: bool,
}

impl Default for Grid {
    fn default() -> Self {
        let axis = |places: &str| Axis { places: places.into(), labels: String::new(), before: "2000 mm".into(), past: "2000 mm".into() };
        Self {
            origin: std::array::from_fn(|_| "0 mm".to_string()),
            axes: [axis("0 4*6000"), axis("0 2*5000"), axis("0 4000")],
            color: DEFAULT_COLOR,
            magnetic: true,
        }
    }
}

impl Grid {
    fn params(&self) -> Value {
        let axis = |a: &Axis| json!({"places": a.places, "labels": a.labels, "before": a.before, "past": a.past});
        let [x, y, z] = self.axes.each_ref().map(axis);
        json!({"origin": self.origin, "x": x, "y": y, "z": z, "color": self.color, "magnetic": self.magnetic})
    }

    /// The grid as it would be saved in a component that stands at `frame`, and where it is in the
    /// world; None while something typed cannot be read.
    pub(crate) fn placed(&self, app: &SolveApp, frame: &Mat) -> Option<Placed> {
        let doc = &app.session.doc;
        let length = |e: &String| Expr::from(doc.with_design_unit(e, ValueKind::Length));
        let axis = |a: &Axis| SavedAxis { places: a.places.clone(), labels: a.labels.clone(), beyond: [&a.before, &a.past].map(length) };
        let [x, y, z] = self.axes.each_ref().map(axis);
        let grid = AxisGrid { origin: self.origin.each_ref().map(length), x, y, z, color: self.color, magnetic: self.magnetic };
        let origin = doc.eval_point(&grid.origin).ok()?;
        let along = |v: Vec3| solidcraft_engine::doc::apply_vector(frame, v);
        let plane = Plane::new(origin, along(Vec3::X), along(Vec3::Y))?;
        Some(Placed { plane, layout: grid.layout(&doc.evaluation_values()).ok()?, color: self.color, magnetic: self.magnetic })
    }

    fn of_saved(app: &SolveApp, grid: &AxisGrid, frame: &Mat) -> Grid {
        let length = |e: &Expr| shown_expr(e, ValueKind::Length);
        let axis = |a: &SavedAxis| {
            let [before, past] = a.beyond.each_ref().map(length);
            Axis { places: a.places.clone(), labels: a.labels.clone(), before, past }
        };
        let origin = match app.session.doc.eval_point(&grid.origin) {
            // Expressions hold only where the component's axes are the world's.
            Ok(at) if !solidcraft_engine::doc::is_identity(frame) => {
                let at = solidcraft_engine::doc::apply_point(frame, at);
                [at.x, at.y, at.z].map(|v| format!("{v} mm"))
            }
            _ => grid.origin.each_ref().map(length),
        };
        Grid { origin, axes: [&grid.x, &grid.y, &grid.z].map(axis), color: grid.color, magnetic: grid.magnetic }
    }
}

/// A new Axis Grid dialog for `frame.grid`.
pub fn start(id: &str) -> Option<(Kind, Vec<SelInput>)> {
    (id == "frame.grid").then(|| (Kind::AxisGrid(Box::default()), Vec::new()))
}

/// The dialog's rows; true when Enter was pressed.
pub fn rows(app: &SolveApp, host: &mut impl ToolBody, g: &mut Grid) -> bool {
    let mut enter = host.show([Field::hint("grid_places_hint", tr!(app, "ui.axis_grid.places_hint"))]);
    let names = [
        ("grid_x", tr!(app, "ui.axis_grid.x"), tr!(app, "ui.axis_grid.places")),
        ("grid_y", tr!(app, "ui.axis_grid.y"), tr!(app, "ui.axis_grid.places")),
        ("grid_z", tr!(app, "ui.axis_grid.z"), tr!(app, "ui.axis_grid.heights")),
    ];
    let keys = [
        ["grid_x_places", "grid_x_labels", "grid_x_before", "grid_x_past"],
        ["grid_y_places", "grid_y_labels", "grid_y_before", "grid_y_past"],
        ["grid_z_places", "grid_z_labels", "grid_z_before", "grid_z_past"],
    ];
    for ((axis, (heading, title, places)), [at, labels, before, past]) in g.axes.iter_mut().zip(names).zip(keys) {
        enter |= host.show([
            Field::content(heading, Content::Heading(title)),
            Field::text(at, places, &mut axis.places, ""),
            Field::text(labels, tr!(app, "ui.axis_grid.labels"), &mut axis.labels, ""),
            Field::expr(before, tr!(app, "ui.axis_grid.before"), &mut axis.before, ""),
            Field::expr(past, tr!(app, "ui.axis_grid.past"), &mut axis.past, ""),
        ]);
    }
    let [x, y, z] = &mut g.origin;
    enter |= host.show([
        Field::content("grid_origin", Content::Heading(tr!(app, "ui.axis_grid.origin"))),
        Field::expr("grid_origin_x", tr!(app, "ui.axis_grid.origin_x"), x, ""),
        Field::expr("grid_origin_y", tr!(app, "ui.axis_grid.origin_y"), y, ""),
        Field::expr("grid_origin_z", tr!(app, "ui.axis_grid.origin_z"), z, ""),
        Field::toggle("grid_magnetic", tr!(app, "ui.axis_grid.magnetic"), &mut g.magnetic),
    ]);
    let mut activated = false;
    host.show([Field::accessory(
        "grid_color",
        Accessory::ColorWheel { label: tr!(app, "ui.axis_grid.color"), rgb: &mut g.color, activated: &mut activated },
    )]);
    enter
}

/// The `frame.grid` call the dialog makes.
pub fn commands(g: &Grid, extra: &Map<String, Value>) -> Result<Vec<(String, Value)>, String> {
    let mut args = g.params();
    if let Value::Object(object) = &mut args {
        for (key, value) in extra {
            object.entry(key.clone()).or_insert_with(|| value.clone());
        }
    }
    Ok(vec![("frame.grid".to_string(), args)])
}

/// Edit Feature: a dialog holding a saved grid's values.
pub fn for_feature(app: &SolveApp, kind: &FeatureKind, frame: &Mat) -> Option<(Kind, Vec<SelInput>, Map<String, Value>)> {
    let FeatureKind::AxisGrid { grid } = kind else { return None };
    Some((Kind::AxisGrid(Box::new(Grid::of_saved(app, grid, frame))), Vec::new(), Map::new()))
}
