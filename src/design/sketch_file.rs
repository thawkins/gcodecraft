//! How a sketch is written in a project file.

use super::file::{list, number, text, vec3_from};
use super::hatch::Hatch;
use super::sketch::{Curve, Form, Rule, Sketch, Vec2};
use super::solid::{Making, SketchSolid, Spindle};
use super::underlay::{Picture, Underlay};
use super::workplane::Workplane;
use crate::codec::{base64, base64_decode};
use crate::geometry::Vec3;
use serde_json::{json, Value};

pub fn to_json(sketch: &Sketch) -> Value {
    let plane = &sketch.plane;
    let mut v = json!({});
    if let Some(solid) = sketch.solid {
        v["solid"] = solid.to_string().into();
    }
    if let Some(underlay) = &sketch.underlay {
        v["underlay"] = json!({
            "png": base64(underlay.picture.png()),
            "middle": [underlay.middle.x, underlay.middle.y],
            "width": underlay.width,
            "opacity": underlay.opacity,
        });
    }
    let points = sketch.points.iter().map(|p| json!([p.x, p.y]));
    let own = json!({
        "id": sketch.id.to_string(),
        "name": sketch.name,
        "plate": sketch.plate.to_string(),
        "plane": {
            "base": [plane.base.x, plane.base.y, plane.base.z],
            "offset": plane.offset,
            "rotation": [plane.rotation.x, plane.rotation.y, plane.rotation.z],
        },
        "points": points.collect::<Vec<_>>(),
        "curves": sketch.curves.iter().map(curve_json).collect::<Vec<_>>(),
        "rules": sketch.rules.iter().map(rule_json).collect::<Vec<_>>(),
    });
    if let (Some(v), Value::Object(own)) = (v.as_object_mut(), own) {
        v.extend(own);
    }
    v
}

fn curve_json(curve: &Curve) -> Value {
    let mut v = match &curve.form {
        Form::Line { .. } => json!({ "kind": "line" }),
        Form::Arc { .. } => json!({ "kind": "arc" }),
        Form::Circle { radius, .. } => json!({ "kind": "circle", "radius": radius }),
        Form::Spline { .. } => json!({ "kind": "spline" }),
    };
    v["points"] = json!(curve.form.points());
    if curve.guide {
        v["guide"] = true.into();
    }
    v
}

fn rule_json(rule: &Rule) -> Value {
    match rule {
        Rule::Size { curve, mm } => json!({ "kind": "size", "of": [curve], "mm": mm }),
        Rule::Angle {
            line,
            from,
            degrees,
        } => {
            let of: Vec<usize> = std::iter::once(*line).chain(*from).collect();
            json!({ "kind": "angle", "of": of, "degrees": degrees })
        }
        Rule::Equal { curves } => json!({ "kind": "equal", "of": curves }),
    }
}

pub fn from_json(v: &Value) -> Result<Sketch, String> {
    let plane = v.get("plane").ok_or("A sketch in it has no plane.")?;
    let mut sketch = Sketch {
        id: text(v, "id")?.parse()?,
        name: text(v, "name")?.into(),
        plate: text(v, "plate")?.parse()?,
        plane: Workplane {
            base: vec3_from(plane, "base", 0.0),
            offset: number(plane, "offset"),
            rotation: vec3_from(plane, "rotation", 0.0),
        },
        solid: match v.get("solid") {
            Some(_) => Some(text(v, "solid")?.parse()?),
            None => None,
        },
        points: list(v, "points").map(place).collect(),
        curves: list(v, "curves")
            .map(curve_from)
            .collect::<Result<_, String>>()?,
        rules: list(v, "rules")
            .map(rule_from)
            .collect::<Result<_, String>>()?,
        underlay: v.get("underlay").map(underlay_from).transpose()?,
    };
    sketch.clamp();
    Ok(sketch)
}

/// A solid made from a sketch.
pub fn solid_to_json(solid: &SketchSolid) -> Value {
    let by = solid.scale();
    let others: Vec<Value> = solid.making().others().iter().map(to_json).collect();
    let making = match solid.making() {
        Making::Extrude { height, both } => {
            json!({ "kind": "extrude", "height": height, "both": both })
        }
        Making::Revolve { about, degrees } => {
            let about = match about {
                Spindle::X => "x",
                Spindle::Y => "y",
                Spindle::Guide => "guide",
            };
            json!({ "kind": "revolve", "about": about, "degrees": degrees })
        }
        Making::Sweep { .. } => json!({ "kind": "sweep", "others": others }),
        Making::Loft { straight, .. } => {
            json!({ "kind": "loft", "straight": straight, "others": others })
        }
        Making::Hatch(hatch) => json!({
            "kind": "hatch",
            "height": hatch.height,
            "line": hatch.line,
            "per_inch": hatch.per_inch,
            "upright": hatch.upright,
        }),
    };
    json!({
        "sketch": to_json(solid.sketch()),
        "making": making,
        "scale": [by.x, by.y, by.z],
    })
}

pub fn solid_from(v: &Value) -> Result<SketchSolid, String> {
    let part = |key: &str| {
        v.get(key)
            .ok_or_else(|| format!("Something in it has no \"{key}\"."))
    };
    let making = part("making")?;
    let flag = |key: &str| making.get(key).and_then(Value::as_bool).unwrap_or(false);
    let mut others = list(making, "others")
        .map(from_json)
        .collect::<Result<Vec<_>, _>>()?;
    let made = match text(making, "kind")? {
        "extrude" => Making::Extrude {
            height: number(making, "height"),
            both: flag("both"),
        },
        "revolve" => Making::Revolve {
            about: match text(making, "about")? {
                "x" => Spindle::X,
                "y" => Spindle::Y,
                "guide" => Spindle::Guide,
                other => return Err(format!("A shape in it turns about \"{other}\".")),
            },
            degrees: number(making, "degrees"),
        },
        "sweep" => Making::Sweep {
            path: Box::new(others.pop().ok_or("A sweep in it has no path.")?),
        },
        "loft" => Making::Loft {
            through: others,
            straight: flag("straight"),
        },
        "hatch" => Making::Hatch(Hatch {
            height: number(making, "height"),
            line: number(making, "line"),
            per_inch: number(making, "per_inch"),
            upright: flag("upright"),
        }),
        other => return Err(format!("\"{other}\" is not a known way to make a solid.")),
    };
    let scale: Vec3 = vec3_from(v, "scale", 1.0);
    SketchSolid::of(from_json(part("sketch")?)?, made, scale)
}

fn place(v: &Value) -> Vec2 {
    let at = |i: usize| v.get(i).and_then(Value::as_f64).unwrap_or_default();
    Vec2::new(at(0), at(1))
}

fn underlay_from(v: &Value) -> Result<Underlay, String> {
    let png = base64_decode(text(v, "png")?).ok_or("A picture in it is damaged.")?;
    let mut underlay = Underlay::new(Picture::from_png(png)?);
    underlay.middle = v.get("middle").map(place).unwrap_or_default();
    let number = |key: &str| v.get(key).and_then(Value::as_f64);
    underlay.width = number("width").unwrap_or(underlay.width);
    underlay.opacity = number("opacity").map_or(underlay.opacity, |o| o as f32);
    Ok(underlay)
}

/// The numbers of points or curves in a list.
fn numbers(v: &Value, key: &str) -> Vec<usize> {
    list(v, key)
        .filter_map(|n| usize::try_from(n.as_u64()?).ok())
        .collect()
}

fn curve_from(v: &Value) -> Result<Curve, String> {
    let points = numbers(v, "points");
    let form = match (text(v, "kind")?, points.as_slice()) {
        ("line", &[from, to]) => Form::Line { from, to },
        ("arc", &[middle, from, to]) => Form::Arc { middle, from, to },
        ("circle", &[middle]) => Form::Circle {
            middle,
            radius: v.get("radius").and_then(Value::as_f64).unwrap_or(1.0),
        },
        ("spline", _) => Form::Spline { through: points },
        (kind, _) => return Err(format!("A sketch in it has an unknown curve, \"{kind}\".")),
    };
    let guide = v.get("guide").and_then(Value::as_bool).unwrap_or(false);
    Ok(Curve { form, guide })
}

fn rule_from(v: &Value) -> Result<Rule, String> {
    let of = numbers(v, "of");
    let value = |key: &str| v.get(key).and_then(Value::as_f64).unwrap_or_default();
    Ok(match (text(v, "kind")?, of.as_slice()) {
        ("size", &[curve]) => Rule::Size {
            curve,
            mm: value("mm"),
        },
        ("angle", &[line, ref from @ ..]) => Rule::Angle {
            line,
            from: from.first().copied(),
            degrees: value("degrees"),
        },
        ("equal", &[a, b]) => Rule::Equal { curves: [a, b] },
        (kind, _) => return Err(format!("A sketch in it has an unknown rule, \"{kind}\".")),
    })
}

#[cfg(test)]
mod tests {
    use super::super::underlay::tests::picture;
    use super::super::workplane::BasePlane;
    use super::super::{file, Design};
    use super::*;

    #[test]
    fn test_a_sketch_comes_back_exactly_as_it_was() {
        let mut design = Design {
            workplane: Some(BasePlane::Side.into()),
            ..Design::default()
        };
        let mut sketch = design.blank_sketch();
        let lines = sketch.add_rectangle(Vec2::new(0.1, 0.2), Vec2::new(10.0 / 3.0, 7.0));
        let [middle, from, to] =
            [(0.0, 0.0), (5.0, 0.0), (0.0, 5.0)].map(|(x, y)| sketch.point(Vec2::new(x, y)));
        let arc = sketch.add(Form::Arc { middle, from, to });
        let radius = 2.0 / 7.0;
        let circle = sketch.add(Form::Circle { middle, radius });
        let through = vec![from, to, middle];
        sketch.add(Form::Spline { through });
        sketch.curves[lines[0]].guide = true;
        sketch.rules = vec![
            Rule::Size {
                curve: arc,
                mm: 5.0,
            },
            Rule::Angle {
                line: lines[0],
                from: None,
                degrees: 0.1,
            },
            Rule::Angle {
                line: lines[1],
                from: Some(lines[2]),
                degrees: 90.0,
            },
            Rule::Equal {
                curves: [arc, circle],
            },
        ];
        let mut underlay = Underlay::new(picture());
        underlay.middle = Vec2::new(1.0 / 3.0, 2.0);
        underlay.width = 33.3;
        underlay.opacity = 0.7;
        sketch.underlay = Some(underlay);
        design.put_sketch(sketch);
        let text = file::to_json(&design).to_string();
        let mut v = serde_json::from_str(&text).expect("valid JSON");
        let back = file::from_json(&v).expect("a design");
        assert_eq!(back.sketches, design.sketches);
        assert_ne!(back.blank_sketch().id, design.sketches[0].id);
        v["sketches"][0]["curves"][0]["kind"] = "knot".into();
        assert!(file::from_json(&v).is_err_and(|e| e.contains("knot")));
        v["sketches"][0]["curves"][0]["kind"] = "line".into();
        v["sketches"][0]["underlay"]["png"] = "AAAA".into();
        assert!(file::from_json(&v).is_err_and(|e| e.contains("picture")));
    }
}
