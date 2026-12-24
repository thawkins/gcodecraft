include!("../../cases.rs");
use brep_kernel::*;
use std::collections::HashMap;
use std::time::Instant;
type R = Result<BrepSolid, KernelRefusal>;
fn v(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}
fn wt(s: &BrepSolid) -> String {
    match tessellate_brep_watertight(s, 0.05) {
        Err(e) => format!("mesh err {e}"),
        Ok(m) => {
            let mut ids = HashMap::new();
            let id: Vec<usize> = m
                .positions
                .chunks(3)
                .map(|p| {
                    let k = [
                        (p[0] * 1e5).round() as i64,
                        (p[1] * 1e5).round() as i64,
                        (p[2] * 1e5).round() as i64,
                    ];
                    let n = ids.len();
                    *ids.entry(k).or_insert(n)
                })
                .collect();
            let mut e = HashMap::<(usize, usize), i32>::new();
            let mut n = 0;
            for t in m.indices.chunks(3) {
                let a = [id[t[0] as usize], id[t[1] as usize], id[t[2] as usize]];
                if a[0] == a[1] || a[1] == a[2] || a[0] == a[2] {
                    continue;
                }
                n += 1;
                for i in 0..3 {
                    *e.entry((a[i], a[(i + 1) % 3])).or_default() += 1;
                }
            }
            let bad = e
                .iter()
                .filter(|((a, b), c)| **c != 1 || e.get(&(*b, *a)) != Some(&1))
                .count();
            format!("{n} tris, open edges {bad}")
        }
    }
}
fn vol(s: &BrepSolid) -> f64 {
    solid_mass_properties(s)
        .map(|m| m.volume)
        .unwrap_or(f64::NAN)
}
fn show(n: &str, want: f64, f: impl Fn() -> R) {
    let t = Instant::now();
    let r = f();
    let ms = t.elapsed().as_secs_f64() * 1e3;
    match r {
        Err(e) => {
            let s = format!("{e:?}");
            println!(
                "{n:28} ERR {ms:.1}ms {}",
                s.chars().take(260).collect::<String>()
            )
        }
        Ok(s) => {
            let q = vol(&s);
            let m = |s: &BrepSolid| {
                tessellate_brep_watertight(s, 0.05)
                    .map(|m| format!("{:?}{:?}", m.positions, m.indices))
                    .unwrap_or_default()
            };
            let same = f().map(|b| m(&b) == m(&s)).unwrap_or(false);
            let hash = fnv(&m(&s));
            println!(
                "{n:28} hash {hash:016x} {} vol {q:.3} want {want:.3} {ms:.1}ms same={same} {}",
                if (q - want).abs() < 1e-2 {
                    "ok  "
                } else {
                    "DIFF"
                },
                wt(&s)
            )
        }
    }
}
fn face_top(s: &BrepSolid) -> Vec<u64> {
    let vz: Vec<u64> = s
        .vertices
        .iter()
        .filter(|p| (p.point.z - 20.).abs() < 1e-6)
        .map(|p| p.id)
        .collect();
    let _ = vz;
    s.shells
        .iter()
        .flat_map(|q| &q.faces)
        .filter(|f| {
            f.surface
                .control_points
                .iter()
                .flatten()
                .all(|p| (p.z / p.w - 20.).abs() < 1e-6)
        })
        .map(|f| f.id)
        .collect()
}
fn main() {
    let b = make_box_brep(v(0., 0., 0.), 20., 20., 20.).unwrap();
    let c = make_cylinder_brep(v(0., 0., 0.), v(0., 0., 1.), 10., 20.).unwrap();
    let sub = |a: &BrepSolid, b: &BrepSolid| {
        boolean_operation(a, b, BooleanOperation::Subtract, &Default::default()).unwrap()
    };
    let add = |a: &BrepSolid, b: &BrepSolid| {
        boolean_operation(a, b, BooleanOperation::Union, &Default::default()).unwrap()
    };
    let fe = |s: &BrepSolid, p: &[Vec3], r: f64| fillet_edges(s, p, None, r, false, None);
    let ce = |s: &BrepSolid, p: &[Vec3], r: f64| fillet_edges(s, p, None, r, true, None);
    let e0 = [v(0., 0., 10.)];
    let mut all = vec![];
    for a in [0., 20.] {
        for q in [0., 20.] {
            all.push(v(10., a, q));
            all.push(v(a, 10., q));
            all.push(v(a, q, 10.));
        }
    }
    let pi = PI;
    let cv = pi * 2000.;
    let s2 = 0.5f64.sqrt() * 10.;
    let _ = s2;
    show("box edge fillet r3", 8000. - Q * 180., || fe(&b, &e0, 3.));
    show("box 12 edges fillet r3", 7572.62, || fe(&b, &all, 3.));
    show("box corner 3 edges r3", 7888.635, || fe(&b, &all[0..3], 3.));
    show("box edge chamfer 3", 7910., || ce(&b, &e0, 3.));
    show("box 12 edges chamfer 3", 7064., || ce(&b, &all, 3.));
    show("cyl rim fillet r2", cv - rim(10., 2., -1.), || {
        fe(&c, &[v(-10., 0., 20.)], 2.)
    });
    show("cyl rim chamfer 2", cv - 117.286, || {
        ce(&c, &[v(-10., 0., 20.)], 2.)
    });
    let l = sub(&b, &make_box_brep(v(10., 10., 0.), 10., 10., 20.).unwrap());
    show("L inner edge fillet r3", 6000. + Q * 180., || {
        fe(&l, &[v(10., 10., 10.)], 3.)
    });
    let h = sub(
        &b,
        &make_cylinder_brep(v(10., 10., 0.), v(0., 0., 1.), 4., 20.).unwrap(),
    );
    show(
        "hole rim fillet r1",
        8000. - pi * 320. - rim(4., 1., 1.),
        || fe(&h, &[v(6., 10., 20.)], 1.),
    );
    let boss = add(
        &make_box_brep(v(0., 0., 0.), 20., 20., 5.).unwrap(),
        &make_cylinder_brep(v(10., 10., 5.), v(0., 0., 1.), 5., 10.).unwrap(),
    );
    show(
        "boss root fillet r2",
        2000. + pi * 250. + rim(5., 2., 1.),
        || fe(&boss, &[v(5., 10., 5.)], 2.),
    );
    let tee = add(
        &make_cylinder_brep(v(0., 0., 0.), v(0., 0., 1.), 5., 30.).unwrap(),
        &make_cylinder_brep(v(0., 0., 15.), v(1., 0., 0.), 3., 15.).unwrap(),
    );
    show("tee pipe joint fillet r1", 2647.776, || {
        fillet_edges_with_options(&tee, &[v(4., 3., 15.)], None, 1., Default::default(), None)
    });
    show("shell box 2, open top", 3392., || {
        offset_shell(&b, &face_top(&b), 2.).map(|r| r.solid)
    });
    show("shell cyl 2, open top", cv - pi * 64. * 18., || {
        offset_shell(&c, &face_top(&c), 2.).map(|r| r.solid)
    });
    let vert: Vec<Vec3> = all.iter().filter(|p| p.z == 10.).copied().collect();
    let rb = fe(&b, &vert, 3.).unwrap();
    show("shell rounded box 2, open", 3252.938, || {
        offset_shell(&rb, &face_top(&rb), 2.).map(|r| r.solid)
    });
    show("offset box +1", 10648., || {
        offset_solid(&b, 1., OffsetCorners::Sharp).map(|r| r.solid)
    });
    show("offset box -1", 5832., || {
        offset_solid(&b, -1., OffsetCorners::Sharp).map(|r| r.solid)
    });
    show("offset hole-box +0.5", 8452.825, || {
        offset_solid(&h, 0.5, OffsetCorners::Sharp).map(|r| r.solid)
    });
    show("too large fillet r25", f64::NAN, || fe(&b, &e0, 25.));
    show("too thick shell 15", f64::NAN, || {
        offset_shell(&b, &face_top(&b), 15.).map(|r| r.solid)
    });
    let f = fe(&b, &all, 3.).unwrap();
    let t = export_step(&[f.clone(), c.clone()], "t", "mm", "2026-01-01T00:00:00").unwrap();
    let r = import_step(&t).unwrap();
    println!(
        "STEP {} bytes volumes {:?}",
        t.len(),
        r.iter().map(vol).collect::<Vec<_>>()
    );
    std::fs::write("brep.step", &t).unwrap();
    match std::fs::read_to_string("../occt/occt.step").map(|t| import_step(&t)) {
        Ok(Ok(r)) => println!(
            "reads OCCT STEP: {:?}",
            r.iter().map(vol).collect::<Vec<_>>()
        ),
        e => println!("occt step: {:?}", e.map(|r| r.err())),
    }
}
