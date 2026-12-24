//! Steel Beam form. Geometry and validation stay in `frame.beam`; the two points are placed and
//! dragged in the view (`steel_beam_handles`).

use serde_json::{Map, Value, json};
use solidcraft_engine::doc::construct::GeoRef;
use solidcraft_engine::doc::expr::Kind as ValueKind;
use solidcraft_engine::doc::frame::ProfileSpec;
use solidcraft_engine::doc::frame::sizes::{Family, standard_sizes};
use solidcraft_engine::doc::steel_beam::{Along as SavedAlong, AtDepth, Attach, Beam as Saved, CLASS_COLORS, OnPlane, Turn};
use solidcraft_engine::doc::{Expr, Feature, FeatureKind, Mat};

use crate::SolveApp;
use crate::dialogs::tool_body::ToolBody;
use crate::dialogs::{Kind, shown_expr};
use crate::selection::SelInput;
use crate::tool_form::{Accessory, Content, Field, Numeric, Swatch};
use cad_values::Vec3;

/// The families as the profile catalogue lists them: beams first, then what stands beside them.
const CATALOGUE: &[Family] = &[
    Family::Ipe,
    Family::Hea,
    Family::Heb,
    Family::Hem,
    Family::Upn,
    Family::Upe,
    Family::Rsa,
    Family::Shs,
    Family::Rhs,
    Family::Chs,
    Family::Fl,
    Family::Rd,
    Family::Rsc,
    Family::Pfc,
];

/// The densities (g/cm³) a steel or iron has, which the material catalogue is made of.
const STEEL: std::ops::RangeInclusive<f64> = 7.0..=8.1;

/// Sketch lines and arcs picked for the beam to run along.
#[derive(Clone, Debug, PartialEq)]
pub struct Along {
    pub sketch: u64,
    pub curves: Vec<String>,
    pub reversed: bool,
    /// One beam along all the curves, not one along each.
    pub joined: bool,
}

#[derive(Clone, Debug)]
pub struct Beam {
    /// The start and end points in the world, as typed or placed.
    pub points: [[String; 3]; 2],
    /// How many of the points have been placed.
    pub placed: usize,
    /// What each point is attached to, as `frame.beam` takes it; `points` is then where it is.
    pub attached: [Option<Value>; 2],
    /// The sketch curves the beam runs along, which give both points.
    pub along: Option<Along>,
    pub name: String,
    /// The name the edited beam has; its body is renamed when the form's differs.
    was_named: Option<String>,
    /// The catalogue size, or the edited beam's own section when it is none.
    pub size: String,
    custom: Option<ProfileSpec>,
    pub material: String,
    pub finish: String,
    pub class: u32,
    pub part_prefix: String,
    pub part_start: u32,
    pub assembly_prefix: String,
    pub assembly_start: u32,
    pub plane: usize,
    pub plane_offset: String,
    pub rotation: usize,
    pub rotation_angle: String,
    pub depth: usize,
    pub depth_offset: String,
    pub offsets: [[String; 3]; 2],
}

fn index_of<T: PartialEq>(all: &[T], value: &T) -> usize {
    all.iter().position(|v| v == value).unwrap_or(0)
}

impl Default for Beam {
    fn default() -> Self {
        let zero = || std::array::from_fn(|_| "0 mm".to_string());
        Self {
            points: [zero(), zero()],
            placed: 0,
            attached: [None, None],
            along: None,
            name: "BEAM".into(),
            was_named: None,
            size: "IPE 200".into(),
            custom: None,
            material: "S235JR".into(),
            finish: String::new(),
            class: 3,
            part_prefix: "w".into(),
            part_start: 1,
            assembly_prefix: "B".into(),
            assembly_start: 1,
            plane: index_of(&OnPlane::ALL, &OnPlane::default()),
            plane_offset: "0 mm".into(),
            rotation: index_of(&Turn::ALL, &Turn::default()),
            rotation_angle: "0 deg".into(),
            depth: index_of(&AtDepth::ALL, &AtDepth::default()),
            depth_offset: "0 mm".into(),
            offsets: [zero(), zero()],
        }
    }
}

impl Beam {
    /// Point `end` (0: start, 1: end) in the world, mm.
    pub(crate) fn point(&self, app: &SolveApp, end: usize) -> Option<Vec3> {
        let doc = &app.session.doc;
        let mut at = self.points.get(end)?.iter().map(|e| doc.eval(&doc.with_design_unit(e, ValueKind::Length), ValueKind::Length).ok());
        Some(Vec3::new(at.next()??, at.next()??, at.next()??))
    }

    /// Puts point `end` at `at`. A coordinate that stays where it was keeps its expression.
    pub(crate) fn set_point(&mut self, app: &SolveApp, end: usize, at: Vec3) {
        let was = self.point(app, end);
        let Some(point) = self.points.get_mut(end) else { return };
        let old = was.map(|w| [w.x, w.y, w.z]);
        for (i, (text, value)) in point.iter_mut().zip([at.x, at.y, at.z]).enumerate() {
            if old.and_then(|o| o.get(i).copied()).is_none_or(|o| (o - value).abs() > 1e-9) {
                *text = format!("{value} mm");
            }
        }
    }

    /// Whether the edited beam is a saved one.
    pub(crate) fn is_saved(&self) -> bool {
        self.was_named.is_some()
    }

    /// Whether point `end` takes its place from the model.
    pub(crate) fn follows(&self, end: usize) -> bool {
        self.along.is_some() || self.attached.get(end).is_some_and(Option::is_some)
    }

    /// Puts point `end` at `at`, attached `to` that or free. A beam along curves lets go of them.
    pub(crate) fn place(&mut self, app: &SolveApp, end: usize, at: Vec3, to: Option<Value>) {
        self.along = None;
        self.set_point(app, end, at);
        if let Some(attached) = self.attached.get_mut(end) {
            *attached = to;
        }
    }

    /// Where the curves the beam runs along start and end in the world, and whether they are one
    /// straight line; None while they give no beam or a beam each.
    pub(crate) fn along_ends(&self, app: &SolveApp) -> Option<([Vec3; 2], bool)> {
        let along = self.along.as_ref().filter(|a| a.joined || a.curves.len() == 1)?;
        let s = &app.session;
        let along = SavedAlong { sketch: solidcraft_engine::doc::SketchId(along.sketch), curves: along.curves.clone(), reversed: along.reversed };
        let (ends, straight) = solidcraft_engine::doc::steel_beam::along_ends(&s.doc, &s.model.state(), s.active_component, &along).ok()?;
        let frame = crate::dialogs::feature_frame(s, s.active_component);
        Some((ends.map(|at| solidcraft_engine::doc::apply_point(&frame, at)), straight))
    }

    /// Adds the sketch curve `id` to those the beam runs along, or takes it off again. A first
    /// curve clicked nearer its end (`from_end`) starts the beam there.
    pub(crate) fn toggle_curve(&mut self, sketch: u64, id: &str, from_end: bool) {
        let saved = self.is_saved();
        let along = self.along.get_or_insert_with(|| Along { sketch, curves: Vec::new(), reversed: from_end, joined: saved });
        if along.sketch != sketch {
            return;
        }
        match along.curves.iter().position(|c| c == id) {
            Some(i) => {
                along.curves.remove(i);
            }
            None => along.curves.push(id.to_string()),
        }
        if along.curves.is_empty() {
            self.along = None;
        }
        self.attached = [None, None];
        self.placed = if self.along.is_some() { 2 } else { 0 };
    }

    /// The `frame.beam` parameters the form makes.
    pub(crate) fn params(&self) -> Value {
        fn word<T: serde::Serialize>(all: &[T], index: usize) -> Value {
            all.get(index).and_then(|v| serde_json::to_value(v).ok()).unwrap_or(Value::Null)
        }
        let profile = match &self.custom {
            Some(spec) if self.size.is_empty() => serde_json::to_value(spec).unwrap_or(Value::Null),
            _ => json!({"size": self.size}),
        };
        let [start, end] = &self.points;
        let [start_offset, end_offset] = &self.offsets;
        let mut p = json!({
            "start": start,
            "end": end,
            "beam_name": self.name,
            "profile": profile,
            "material": self.material,
            "finish": self.finish,
            "class": self.class,
            "part_prefix": self.part_prefix,
            "part_start": self.part_start,
            "assembly_prefix": self.assembly_prefix,
            "assembly_start": self.assembly_start,
            "plane": word(&OnPlane::ALL, self.plane),
            "plane_offset": self.plane_offset,
            "rotation": word(&Turn::ALL, self.rotation),
            "rotation_angle": self.rotation_angle,
            "depth": word(&AtDepth::ALL, self.depth),
            "depth_offset": self.depth_offset,
            "start_offset": start_offset,
            "end_offset": end_offset,
        });
        if let Value::Object(o) = &mut p {
            if let Some(along) = &self.along {
                o.insert("along".into(), json!({"sketch": along.sketch, "curves": along.curves, "reversed": along.reversed}));
            } else {
                for (key, to) in ["start_at", "end_at"].into_iter().zip(&self.attached) {
                    o.extend(to.clone().map(|to| (key.to_string(), to)));
                }
            }
        }
        if self.was_named.as_ref().is_some_and(|was| *was != self.name)
            && let Value::Object(o) = &mut p
        {
            o.insert("body_name".into(), json!(self.name));
        }
        p
    }

    /// The form of a saved beam whose component stands at `frame` in the world.
    /// `f` is its feature: its attached points are found in the model before it.
    pub(crate) fn of_saved(app: &SolveApp, beam: &Saved, frame: &Mat, f: &Feature) -> Beam {
        let length = |e: &Expr| shown_expr(e, ValueKind::Length);
        let point = |p: &[Expr; 3]| match app.session.doc.eval_point(p) {
            // Expressions hold only where the component's axes are the world's.
            Ok(at) if !solidcraft_engine::doc::is_identity(frame) => {
                let at = solidcraft_engine::doc::apply_point(frame, at);
                [at.x, at.y, at.z].map(|v| format!("{v} mm"))
            }
            _ => p.each_ref().map(length),
        };
        let size = beam.profile.size.clone().unwrap_or_default();
        let mut points = [point(&beam.start), point(&beam.end)];
        // A point whose attachment is gone shows where it was attached.
        if beam.attached()
            && let Ok(ends) = solidcraft_engine::doc::steel_beam::ends(&app.session.doc, f, &app.session.model.state_before(f.id))
        {
            for (i, (text, at)) in points.iter_mut().zip(ends).enumerate() {
                if beam.along.is_some() || [&beam.start_at, &beam.end_at].get(i).is_some_and(|to| to.is_some()) {
                    let at = solidcraft_engine::doc::apply_point(frame, at);
                    *text = [at.x, at.y, at.z].map(|v| format!("{v} mm"));
                }
            }
        }
        Beam {
            points,
            placed: 2,
            attached: [&beam.start_at, &beam.end_at].map(|to| to.as_ref().and_then(|to| attach_param(to, frame))),
            along: beam.along.as_ref().map(|a| Along { sketch: a.sketch.0, curves: a.curves.clone(), reversed: a.reversed, joined: true }),
            name: beam.name.clone(),
            was_named: Some(beam.name.clone()),
            custom: size.is_empty().then(|| beam.profile.clone()),
            size,
            material: beam.material.clone(),
            finish: beam.finish.clone(),
            class: beam.class,
            part_prefix: beam.part.prefix.clone(),
            part_start: beam.part.start,
            assembly_prefix: beam.assembly.prefix.clone(),
            assembly_start: beam.assembly.start,
            plane: index_of(&OnPlane::ALL, &beam.position.plane),
            plane_offset: length(&beam.position.plane_offset),
            rotation: index_of(&Turn::ALL, &beam.position.rotation),
            rotation_angle: shown_expr(&beam.position.rotation_angle, ValueKind::Angle),
            depth: index_of(&AtDepth::ALL, &beam.position.depth),
            depth_offset: length(&beam.position.depth_offset),
            offsets: [beam.start_offset.each_ref().map(length), beam.end_offset.each_ref().map(length)],
        }
    }
}

/// A saved attachment as `frame.beam` takes it, its picks in the world (`frame` is where the beam's
/// component stands).
fn attach_param(to: &Attach, frame: &Mat) -> Option<Value> {
    let saved = |r: &GeoRef| {
        let mut r = r.clone();
        if let GeoRef::Vertex { at, .. } = &mut r {
            *at = solidcraft_engine::doc::apply_point(frame, *at);
        }
        serde_json::to_value(r).ok()
    };
    Some(match to {
        Attach::Point { at } => json!({"point": saved(at)?}),
        Attach::Grid { grid, x, y, z } => json!({"grid": {"grid": grid.0, "x": x, "y": y, "z": z}}),
        Attach::Crossing { a, b } => json!({"crossing": [saved(a)?, saved(b)?]}),
    })
}

/// A new Steel Beam dialog for `frame.beam`; its points are clicked in the view.
pub fn start(id: &str) -> Option<(Kind, Vec<SelInput>)> {
    (id == "frame.beam").then(|| (Kind::SteelBeam(Box::default()), Vec::new()))
}

/// The profile catalogue, family by family.
fn profile_row(app: &SolveApp, host: &mut impl ToolBody, b: &mut Beam) -> bool {
    let sizes = standard_sizes();
    let (mut names, mut headings): (Vec<&str>, Vec<(usize, &str)>) = (Vec::new(), Vec::new());
    if let Some(custom) = &b.custom {
        // The edited beam's own section, which no catalogue size is: chosen while `size` is empty.
        names.push(&custom.kind);
    }
    for &family in CATALOGUE {
        headings.push((names.len(), family.prefix()));
        names.extend(sizes.iter().filter(|s| s.family == family).map(|s| s.name.as_str()));
    }
    let mut selected = names.iter().position(|n| *n == b.size).unwrap_or(0);
    let before = selected;
    let enter = host.show([Field::content(
        "beam_profile",
        Content::GroupedChoice { label: tr!(app, "ui.steel_beam.profile"), selected: &mut selected, options: &names, headings: &headings },
    )]);
    if selected != before {
        let own = b.custom.is_some() && selected == 0;
        b.size = names.get(selected).filter(|_| !own).map(|n| n.to_string()).unwrap_or_default();
    }
    enter
}

/// The material catalogue: the steels of the library and of this design.
fn material_row(app: &SolveApp, host: &mut impl ToolBody, b: &mut Beam) -> bool {
    let doc = &app.session.doc;
    let mut names: Vec<String> =
        doc.material_names().into_iter().filter(|n| *n == b.material || doc.material_density(n).is_some_and(|d| STEEL.contains(&d))).collect();
    if !names.contains(&b.material) {
        names.insert(0, b.material.clone());
    }
    let options: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut selected = index_of(&names, &b.material);
    let enter = host.show([Field::choice("beam_material", tr!(app, "ui.steel_beam.material"), &mut selected, &options)]);
    if let Some(name) = names.get(selected) {
        b.material.clone_from(name);
    }
    enter
}

/// The classes, each in the colour it gives the beam.
fn class_row(app: &SolveApp, host: &mut impl ToolBody, b: &mut Beam) {
    let label = tr!(app, "ui.steel_beam.class");
    let items = (0u32..)
        .zip(CLASS_COLORS)
        .map(|(class, &[r, g, bl])| Swatch {
            key: class.to_string(),
            rgba: [r, g, bl, 255],
            tip: format!("{label} {class}"),
            enabled: true,
            selected: class == b.class,
            target: Some(format!("dialog:beam_class:{class}")),
        })
        .collect();
    let (mut chosen, mut dragged) = (None, None);
    let caption = b.class.to_string();
    host.show([
        Field::value("beam_class", label, &caption),
        Field::accessory("beam_classes", Accessory::Swatches { items, chosen: &mut chosen, dragged: &mut dragged }),
    ]);
    if let Some(class) = chosen.and_then(|c| c.parse().ok()) {
        b.class = class;
    }
}

/// The dialog's rows; true when Enter was pressed.
pub fn rows(app: &SolveApp, host: &mut impl ToolBody, b: &mut Beam) -> bool {
    match b.placed {
        0 => host.show([Field::hint("beam_place", tr!(app, "ui.steel_beam.place_start"))]),
        1 => host.show([Field::hint("beam_place", tr!(app, "ui.steel_beam.place_end"))]),
        _ => false,
    };
    let saved = b.is_saved();
    if let Some(along) = &mut b.along {
        let count = along.curves.len().to_string();
        host.show([Field::value("beam_along", tr!(app, "ui.steel_beam.along"), &count)]);
        if along.curves.len() > 1 && !saved {
            host.show([Field::toggle("beam_joined", tr!(app, "ui.steel_beam.joined"), &mut along.joined)]);
        }
        host.show([
            Field::toggle("beam_reversed", tr!(app, "ui.steel_beam.reversed"), &mut along.reversed),
            Field::hint("beam_more", tr!(app, "ui.steel_beam.more_curves")),
        ]);
    } else if b.placed > 0 {
        let word = |to: &Option<Value>| if to.is_some() { tr!(app, "ui.steel_beam.attached") } else { tr!(app, "ui.steel_beam.free") };
        let [start, end] = b.attached.each_ref().map(word);
        host.show([Field::value("beam_start_at", tr!(app, "ui.steel_beam.start_point"), start)]);
        if b.placed > 1 {
            host.show([Field::value("beam_end_at", tr!(app, "ui.steel_beam.end_point"), end)]);
        }
    }
    let mut enter = host.show([
        Field::content("beam_general", Content::Heading(tr!(app, "ui.steel_beam.general"))),
        Field::text("beam_name", tr!(app, "ui.steel_beam.name"), &mut b.name, ""),
    ]);
    enter |= profile_row(app, host, b);
    enter |= material_row(app, host, b);
    enter |= host.show([Field::text("beam_finish", tr!(app, "ui.steel_beam.finish"), &mut b.finish, "")]);
    class_row(app, host, b);
    enter |= host.show([
        Field::content("beam_numbering", Content::Heading(tr!(app, "ui.steel_beam.numbering"))),
        Field::text("beam_part_prefix", tr!(app, "ui.steel_beam.part_prefix"), &mut b.part_prefix, ""),
        Field::numeric("beam_part_start", Numeric::Unsigned(tr!(app, "ui.steel_beam.part_start"), &mut b.part_start, 0..=u32::MAX, 1.0, "")),
        Field::text("beam_assembly_prefix", tr!(app, "ui.steel_beam.assembly_prefix"), &mut b.assembly_prefix, ""),
        Field::numeric(
            "beam_assembly_start",
            Numeric::Unsigned(tr!(app, "ui.steel_beam.assembly_start"), &mut b.assembly_start, 0..=u32::MAX, 1.0, ""),
        ),
    ]);
    // In the order of `OnPlane::ALL`, `Turn::ALL` and `AtDepth::ALL`.
    let planes = [tr!(app, "ui.steel_beam.middle"), tr!(app, "ui.steel_beam.right"), tr!(app, "ui.steel_beam.left")];
    let turns = [tr!(app, "ui.steel_beam.front"), tr!(app, "ui.steel_beam.top"), tr!(app, "ui.steel_beam.back"), tr!(app, "ui.steel_beam.below")];
    let depths = [tr!(app, "ui.steel_beam.middle"), tr!(app, "ui.steel_beam.front"), tr!(app, "ui.steel_beam.behind")];
    enter |= host.show([
        Field::content("beam_position", Content::Heading(tr!(app, "ui.steel_beam.position"))),
        Field::choice("beam_plane", tr!(app, "ui.steel_beam.plane"), &mut b.plane, &planes),
        Field::expr("beam_plane_offset", tr!(app, "ui.steel_beam.plane_offset"), &mut b.plane_offset, ""),
        Field::choice("beam_rotation", tr!(app, "ui.steel_beam.rotation"), &mut b.rotation, &turns),
        Field::expr("beam_rotation_angle", tr!(app, "ui.steel_beam.rotation_angle"), &mut b.rotation_angle, ""),
        Field::choice("beam_depth", tr!(app, "ui.steel_beam.depth"), &mut b.depth, &depths),
        Field::expr("beam_depth_offset", tr!(app, "ui.steel_beam.depth_offset"), &mut b.depth_offset, ""),
    ]);
    let [[sx, sy, sz], [ex, ey, ez]] = &mut b.offsets;
    enter |= host.show([
        Field::content("beam_end_offset", Content::Heading(tr!(app, "ui.steel_beam.end_offset"))),
        Field::expr("beam_start_dx", tr!(app, "ui.steel_beam.start_dx"), sx, ""),
        Field::expr("beam_start_dy", tr!(app, "ui.steel_beam.start_dy"), sy, ""),
        Field::expr("beam_start_dz", tr!(app, "ui.steel_beam.start_dz"), sz, ""),
        Field::expr("beam_end_dx", tr!(app, "ui.steel_beam.end_dx"), ex, ""),
        Field::expr("beam_end_dy", tr!(app, "ui.steel_beam.end_dy"), ey, ""),
        Field::expr("beam_end_dz", tr!(app, "ui.steel_beam.end_dz"), ez, ""),
    ]);
    enter
}

/// The `frame.beam` call the dialog makes, or the point that is still to be placed.
pub fn commands(app: &SolveApp, b: &Beam, extra: &Map<String, Value>) -> Result<Vec<(String, Value)>, String> {
    match b.placed {
        0 => return Err(tr!(app, "ui.steel_beam.place_start").into()),
        1 => return Err(tr!(app, "ui.steel_beam.place_end").into()),
        _ => {}
    }
    let command = |b: &Beam| {
        let mut args = b.params();
        if let Value::Object(object) = &mut args {
            for (key, value) in extra {
                object.entry(key.clone()).or_insert_with(|| value.clone());
            }
        }
        ("frame.beam".to_string(), args)
    };
    // Curves that are not joined carry a beam each.
    if let Some(along) = b.along.as_ref().filter(|a| !a.joined) {
        let one = |curve: &String| Beam { along: Some(Along { curves: vec![curve.clone()], ..along.clone() }), ..b.clone() };
        return Ok(along.curves.iter().map(|c| command(&one(c))).collect());
    }
    Ok(vec![command(b)])
}

/// Edit Feature: a dialog holding a saved beam's values.
pub fn for_feature(app: &SolveApp, f: &Feature, kind: &FeatureKind, frame: &Mat) -> Option<(Kind, Vec<SelInput>, Map<String, Value>)> {
    let FeatureKind::SteelBeam { beam } = kind else { return None };
    Some((Kind::SteelBeam(Box::new(Beam::of_saved(app, beam, frame, f))), Vec::new(), Map::new()))
}
