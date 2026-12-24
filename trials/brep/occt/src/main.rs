include!("../../cases.rs");
use cadrum::*;
use std::time::Instant;
fn wt(s: &Solid) -> String {
    match Solid::mesh([s], Default::default()) {
        Err(e) => format!("mesh err {e:?}"),
        Ok(m) => {
            let mut ids = std::collections::HashMap::new();
            let id: Vec<usize> = m
                .vertices
                .iter()
                .map(|v| {
                    let k = (
                        (v.x * 1e5).round() as i64,
                        (v.y * 1e5).round() as i64,
                        (v.z * 1e5).round() as i64,
                    );
                    let n = ids.len();
                    *ids.entry(k).or_insert(n)
                })
                .collect();
            let mut e = std::collections::HashMap::<(usize, usize), i32>::new();
            let mut n = 0;
            for t in m.indices.chunks(3) {
                let a = [id[t[0]], id[t[1]], id[t[2]]];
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
fn show(n: &str, want: f64, f: impl Fn() -> Result<Solid, Error>) {
    let t = Instant::now();
    let r = f();
    let ms = t.elapsed().as_secs_f64() * 1e3;
    match r {
        Err(e) => println!("{n:28} ERR {e:?} {ms:.1}ms"),
        Ok(s) => {
            let v = s.volume();
            let same = f()
                .map(|b| {
                    let m = |s: &Solid| {
                        Solid::mesh([s], Default::default())
                            .map(|m| format!("{:?}{:?}", m.vertices, m.indices))
                            .unwrap_or_default()
                    };
                    m(&b) == m(&s)
                })
                .unwrap_or(false);
            let hash = fnv(&Solid::mesh([&s], Default::default())
                .map(|m| format!("{:?}{:?}", m.vertices, m.indices))
                .unwrap_or_default());
            println!(
                "{n:28} hash {hash:016x} {} vol {v:.3} want {want:.3} {ms:.1}ms same={same} {}",
                if (v - want).abs() < 1e-2 * 1.0 {
                    "ok "
                } else {
                    "DIFF"
                },
                wt(&s)
            )
        }
    }
}
fn main() {
    let b = Solid::cube(DVec3::ZERO, DVec3::splat(20.));
    let c = Solid::cylinder(10., DVec3::Z * 20.);
    let mid = |e: &Edge| (e.start_point() + e.end_point()) / 2.;
    let at = |s: &Solid, p: DVec3| -> Vec<Edge> {
        s.iter_edge()
            .filter(|e| (e.project(p).0 - p).length() < 1e-6)
            .map(|e| e.shallow())
            .collect()
    };
    let _ = mid;
    let pi = std::f64::consts::PI;
    show("box edge fillet r3", 8000. - Q * 180., || {
        b.fillet_edges(3., &at(&b, DVec3::new(0., 0., 10.)))
    });
    show("box 12 edges fillet r3", 7572.62, || {
        b.fillet_edges(3., b.iter_edge())
    });
    show("box corner 3 edges r3", 7888.63, || {
        b.fillet_edges(
            3.,
            b.iter_edge()
                .filter(|e| e.start_point().length() < 1e-6 || e.end_point().length() < 1e-6),
        )
    });
    show("box edge chamfer 3", 7910., || {
        b.chamfer_edges(3., &at(&b, DVec3::new(0., 0., 10.)))
    });
    show("box 12 edges chamfer 3", 0., || {
        b.chamfer_edges(3., b.iter_edge())
    });
    let cv = pi * 2000.;
    show("cyl rim fillet r2", cv - rim(10., 2., -1.), || {
        c.fillet_edges(2., &at(&c, DVec3::new(10., 0., 20.)))
    });
    show("cyl rim chamfer 2", cv - 117.286, || {
        c.chamfer_edges(2., &at(&c, DVec3::new(10., 0., 20.)))
    });
    let l = (&b - &Solid::cube(DVec3::new(10., 10., 0.), DVec3::splat(20.)))
        .build()
        .unwrap();
    show("L inner edge fillet r3", 6000. + Q * 180., || {
        l.fillet_edges(3., &at(&l, DVec3::new(10., 10., 10.)))
    });
    let h = (&b - &Solid::cylinder(4., DVec3::Z * 20.).translate(DVec3::new(10., 10., 0.)))
        .build()
        .unwrap();
    let hv = 8000. - pi * 320.;
    show("hole rim fillet r1", hv - rim(4., 1., 1.), || {
        h.fillet_edges(1., &at(&h, DVec3::new(14., 10., 20.)))
    });
    let boss = (&Solid::cube(DVec3::ZERO, DVec3::new(20., 20., 5.))
        + &Solid::cylinder(5., DVec3::Z * 10.).translate(DVec3::new(10., 10., 5.)))
        .build()
        .unwrap();
    show(
        "boss root fillet r2",
        2000. + pi * 250. + rim(5., 2., 1.),
        || boss.fillet_edges(2., &at(&boss, DVec3::new(15., 10., 5.))),
    );
    let tee = (&Solid::cylinder(5., DVec3::Z * 30.)
        + &Solid::cylinder(3., DVec3::X * 15.).translate(DVec3::Z * 15.))
        .build()
        .unwrap();
    show("tee pipe joint fillet r1", 0., || {
        tee.fillet_edges(
            1.,
            &at(&tee, DVec3::new(5., 0., 12.))
                .into_iter()
                .chain(at(&tee, DVec3::new(4., 0., 18.)))
                .chain(at(&tee, DVec3::new(4., 3., 15.)))
                .collect::<Vec<_>>(),
        )
    });
    show("shell box 2, open top", 3392., || {
        b.shell(
            -2.,
            b.iter_face().filter(|f| (f.center().z - 20.).abs() < 1e-6),
        )
    });
    show("shell cyl 2, open top", cv - pi * 64. * 18., || {
        c.shell(
            -2.,
            c.iter_face().filter(|f| (f.center().z - 20.).abs() < 1e-6),
        )
    });
    let rb = b
        .fillet_edges(
            3.,
            b.iter_edge()
                .filter(|e| (e.start_point().z - e.end_point().z).abs() > 1.),
        )
        .unwrap();
    show("shell rounded box 2, open", 3252.94, || {
        rb.shell(
            -2.,
            rb.iter_face().filter(|f| (f.center().z - 20.).abs() < 1e-6),
        )
    });
    show("offset box +1", 10648., || b.offset(1., b.iter_face()));
    show("offset box -1", 5832., || b.offset(-1., b.iter_face()));
    show("offset hole-box +0.5", 0., || h.offset(0.5, h.iter_face()));
    show("too large fillet r25", f64::NAN, || {
        b.fillet_edges(25., &at(&b, DVec3::new(0., 0., 10.)))
    });
    show("too thick shell 15", f64::NAN, || {
        b.shell(-15., b.iter_face().take(1))
    });
    let f = b.fillet_edges(3., b.iter_edge()).unwrap();
    let mut o = vec![];
    f.shallow();
    Solid::write_step([&f, &c], &mut o, Default::default()).unwrap();
    let r = Solid::read_step(&mut o.as_slice(), Default::default()).unwrap();
    println!(
        "STEP {} bytes, volumes {:?} vs {} {}",
        o.len(),
        r.iter().map(|s| s.volume()).collect::<Vec<_>>(),
        f.volume(),
        c.volume()
    );
    std::fs::write("occt.step", &o).unwrap();
}
