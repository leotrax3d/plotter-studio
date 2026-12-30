//! Die einzige Stelle, an der zwischen Stift- und Düsenkoordinaten umgerechnet wird.

use crate::geom::Point;

/// `offset` ist die Lage des Stifts relativ zur Düse.
pub fn pen_to_nozzle(pen: Point, offset: Point) -> Point {
    pen - offset
}

pub fn nozzle_to_pen(nozzle: Point, offset: Point) -> Point {
    nozzle + offset
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::pt;
    use crate::profile::Profile;

    #[test]
    fn versatz() {
        let offset = Profile::default().offset;
        assert_eq!(pen_to_nozzle(pt(100.0, 100.0), offset), pt(88.0, 139.0));
        assert_eq!(nozzle_to_pen(pt(88.0, 139.0), offset), pt(100.0, 100.0));
    }
}
