use plotter_core::geom::{bounds, pt};
use plotter_core::svg::{SvgError, SvgNote, import};

const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="50mm" viewBox="0 0 100 50">
<g transform="translate(10 5)"><g transform="scale(2)">
<path d="M0 0 L10 0 L10 10 Z" fill="none" stroke="#ff0000"/></g></g>
<circle cx="50" cy="25" r="10" fill="none" stroke="blue"/>
<rect x="70" y="10" width="5" height="5"/>
</svg>"##;

#[test]
fn transformationen_und_farben() {
    let i = import(SVG.as_bytes(), 0.05).unwrap();
    assert!((i.width - 100.0).abs() < 1e-3 && (i.height - 50.0).abs() < 1e-3);
    let colors: Vec<_> = i.groups.iter().map(|g| g.color).collect();
    assert_eq!(colors, [[255, 0, 0], [0, 0, 255], [0, 0, 0]]);
    // Y zeigt nach hinten: SVG-Punkt (10, 5) liegt bei (10, 45)
    let red = &i.groups[0].lines[0];
    assert_eq!(red.len(), 4);
    for (a, b) in red
        .iter()
        .zip([(10., 45.), (30., 45.), (30., 25.), (10., 45.)])
    {
        assert!(a.dist(pt(b.0, b.1)) < 1e-3, "{a:?} {b:?}");
    }
}

#[test]
fn kurven_halten_die_toleranz() {
    for tol in [0.5, 0.05, 0.01] {
        let i = import(SVG.as_bytes(), tol).unwrap();
        let circle = &i.groups[1].lines;
        for w in circle[0].windows(2) {
            let mid = (w[0] + w[1]) * 0.5;
            let r = mid.dist(pt(50.0, 25.0));
            assert!((r - 10.0).abs() <= tol + 0.005, "{tol}: {r}");
        }
        let b = bounds(circle).unwrap();
        assert!((b.width() - 20.0).abs() < 2.0 * tol + 0.01);
    }
}

#[test]
fn fehler_statt_absturz() {
    assert!(matches!(
        import(b"kein svg", 0.1),
        Err(SvgError::Invalid(_))
    ));
    let empty = br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"/>"#;
    assert_eq!(import(empty, 0.1), Err(SvgError::Empty));
    let dash = br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">
        <path d="M0 0H9" stroke="red" stroke-dasharray="1 1"/></svg>"#;
    assert_eq!(import(dash, 0.1).unwrap().notes, [SvgNote::DashIgnored]);
}

#[test]
fn flaechen_werden_schraffiert() {
    use plotter_core::doc::{Layer, Pen, Project};
    use plotter_core::store;
    // Schwarzes Quadrat mit weißem Kreis darin, daneben ein blauer Kasten mit rotem Strich
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="50mm" viewBox="0 0 100 50">
        <rect width="40" height="40"/><circle cx="20" cy="20" r="10" fill="#fff"/>
        <rect x="60" width="20" height="20" fill="#00f" stroke="#f00"/></svg>"##;
    let i = import(svg, 0.05).unwrap();
    let mut p = Project::default();
    let pen = Pen::default();
    for (n, g) in i.groups.into_iter().enumerate() {
        let name = format!("{:02x?}", g.color);
        let l = Layer::from_vector(n as u32 + 1, name, &pen, g, None);
        p.layers.push(l);
    }
    let find = |p: &Project, c: &str| p.layers.iter().position(|l| l.name == c).unwrap();
    let black = find(&p, "[00, 00, 00]");
    let lines = p.layers[black].placed();
    assert!(lines.len() > 40);
    // Der weiße Kreis bleibt frei. SVG-Mitte (20, 20) liegt bei (20, 30).
    for l in &lines {
        let mid = (l[0] + l[1]) * 0.5;
        assert!(l.len() > 2 || mid.dist(pt(20.0, 30.0)) > 9.5, "{l:?}");
    }
    // Weiß verdeckt nur und wird keine Ebene.
    assert!(p.layers.iter().all(|l| l.name != "[ff, ff, ff]"));
    assert!(p.layers[find(&p, "[ff, 00, 00]")].fill.is_none());
    // Blau ohne eigenen Strich ist eine Ebene nur aus Fläche.
    let blue = find(&p, "[00, 00, ff]");
    let b = p.layers[blue].placed_bounds().unwrap();
    assert!(b.min.dist(pt(60.0, 30.0)) < 0.01 && b.max.dist(pt(80.0, 50.0)) < 0.01);
    // Doppelt so groß bei gleichem Abstand heißt etwa doppelt so viele Zeilen.
    let before = p.layers[blue].lines.len();
    p.layers[blue].placement.scale = pt(2.0, 2.0);
    assert!(p.fit_pens() && !p.fit_pens());
    let after = p.layers[blue].lines.len();
    assert!(after.abs_diff(2 * before) <= 3, "{before} {after}");

    let path = std::env::temp_dir().join(format!("flaechen-{}.plotter", std::process::id()));
    store::save_project(&path, &p).unwrap();
    let back = store::load_project(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(back.layers[blue].lines.len(), after);
    assert_eq!(back.layers[blue].fill.as_ref().unwrap().areas.len(), 1);
}

#[test]
fn verdecktes_und_grosse_kurven() {
    use plotter_core::doc::{Layer, Pen};
    // Blauer Kreis, den ein roter Kasten zur Hälfte verdeckt, dahinter eine Linie
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="6mm" height="6mm" viewBox="0 0 6 6">
        <path d="M0 5.5H6" stroke="#0a0" fill="none"/>
        <circle cx="3" cy="3" r="2" fill="#00f"/><rect x="3" y="0" width="3" height="6" fill="#f00"/></svg>"##;
    let i = import(svg, 0.05).unwrap();
    let pen = Pen::default();
    let mut all = Vec::new();
    for g in i.groups {
        let name = format!("{:02x?}", g.color);
        all.push(Layer::from_vector(1, name, &pen, g, None));
    }
    let find = |c: &str| all.iter().find(|l| l.name == c).unwrap();
    let line = bounds(&find("[00, aa, 00]").placed()).unwrap();
    assert!((line.width() - 3.0).abs() < 1e-3, "{line:?}");
    assert!(
        find("[ff, 00, 00]")
            .source
            .as_ref()
            .unwrap()
            .visible
            .is_none()
    );

    // Von 6 mm auf 200 mm vergrößert bleibt der Kreis rund.
    let mut circle = find("[00, 00, ff]").clone();
    circle.fill.as_mut().unwrap().on = false;
    circle.placement.scale = pt(200.0 / 6.0, 200.0 / 6.0);
    circle.fit_pen(0.5);
    let lines = circle.placed();
    assert_eq!(lines.len(), 1);
    let center = circle.placement.center;
    let r = 2.0 * 200.0 / 6.0;
    for w in lines[0].windows(2) {
        let middle = (w[0] + w[1]) * 0.5;
        assert!(
            (middle.dist(center) - r).abs() < 0.08,
            "{}",
            middle.dist(center) - r
        );
    }
    assert!(lines[0].iter().all(|p| p.x < center.x + 0.01));
    // Auf Wunsch erscheint das Verdeckte wieder.
    circle.source.as_mut().unwrap().hide = false;
    assert!(circle.fit_pen(0.5));
    let b = bounds(&circle.placed()).unwrap();
    assert!((b.width() - 2.0 * r).abs() < 0.1);
}
