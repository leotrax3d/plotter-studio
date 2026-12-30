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
