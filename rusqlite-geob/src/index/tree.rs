use geo::{Distance, Euclidean, Haversine};
use geob::{Geob, SRID, rstar::RStarPoint, types::GeometryRef};
use rstar::{AABB, RTreeObject, SelectionFunction};
use rusqlite::Error;

use crate::index::types::GeometryType;

#[derive(Debug, PartialEq)]
pub struct PointEntry {
    id: i64,
    point: RStarPoint,
    /// Kept for the Z and M ordinates
    geometry: Geob,
}

impl PointEntry {
    fn to_row(&self, distance: Option<f64>) -> Row {
        Row {
            id: self.id,
            geometry: self.geometry.clone(),
            distance,
        }
    }
}

impl RTreeObject for PointEntry {
    type Envelope = AABB<RStarPoint>;

    fn envelope(&self) -> Self::Envelope {
        AABB::from_point(self.point)
    }
}

trait WithId {
    fn id(&self) -> i64;
}

impl WithId for PointEntry {
    fn id(&self) -> i64 {
        self.id
    }
}

#[derive(Debug)]
pub struct GeometryEntry {
    id: i64,
    geometry: Geob,
}

impl GeometryEntry {
    fn to_row(&self) -> Row {
        Row {
            id: self.id,
            geometry: self.geometry.clone(),
            distance: None,
        }
    }
}

impl WithId for GeometryEntry {
    fn id(&self) -> i64 {
        self.id
    }
}

impl RTreeObject for GeometryEntry {
    type Envelope = AABB<RStarPoint>;

    fn envelope(&self) -> Self::Envelope {
        self.geometry.envelope()
    }
}

pub enum RStarTree {
    Point(rstar::RTree<PointEntry>),
    Any(rstar::RTree<GeometryEntry>),
}

/// A row in the result of a query
#[derive(Debug)]
pub struct Row {
    pub id: i64,
    pub geometry: Geob,
    pub distance: Option<f64>,
}

#[derive(Debug)]
pub enum Filter {
    All,
    /// Geometries equal to
    Equal(Geob),
    /// Geometries contained in the envelope of
    Match(Geob),
    /// Distance to a point. Bounds are inclusive
    Distance {
        from: Geob,
        min: f64,
        max: f64,
    },
}

fn module_error(msg: impl Into<String>) -> Error {
    Error::ModuleError(msg.into())
}

/// Only geometries with a finite extent can be indexed
fn is_indexable(geo: &Geob) -> bool {
    let rect: [f64; 4] = geo.geometry().bbox().into();
    rect.iter().all(|m| m.is_finite()) && rect[0] <= rect[2] && rect[1] <= rect[3]
}

fn to_point(geo: &Geob) -> rusqlite::Result<RStarPoint> {
    let GeometryRef::Point(point) = geo.geometry() else {
        return Err(module_error("Index requires a POINT geometry"));
    };
    Ok(RStarPoint::new(point.x(), point.y()))
}

fn point_entry(id: i64, geometry: Geob) -> rusqlite::Result<PointEntry> {
    Ok(PointEntry {
        id,
        point: to_point(&geometry)?,
        geometry,
    })
}

/// A box containing everything within `distance` meters of a longitude and
/// latitude, or `None` if such a box would cross a pole or the antimeridian.
fn geographic_envelope(x: f64, y: f64, distance: f64) -> Option<AABB<RStarPoint>> {
    // Margin for rounding
    let angle = distance / Haversine.radius() * 1.001 + 1e-9;
    let dy = angle.to_degrees();
    if !(y - dy > -90. && y + dy < 90.) {
        return None;
    }
    let dx = (angle.sin() / y.to_radians().cos()).asin().to_degrees();
    if !(x - dx > -180. && x + dx < 180.) {
        return None;
    }
    Some(AABB::from_corners(
        RStarPoint::new(x - dx, y - dy),
        RStarPoint::new(x + dx, y + dy),
    ))
}

/// A box containing everything within `distance` units on the plane, or
/// `None` if it isn't finite.
fn planar_envelope(x: f64, y: f64, distance: f64) -> Option<AABB<RStarPoint>> {
    let rect = [x - distance, y - distance, x + distance, y + distance];
    rect.iter().all(|m| m.is_finite()).then(|| {
        AABB::from_corners(
            RStarPoint::new(rect[0], rect[1]),
            RStarPoint::new(rect[2], rect[3]),
        )
    })
}

impl RStarTree {
    pub fn new(ty: GeometryType) -> RStarTree {
        match ty {
            GeometryType::Point => RStarTree::Point(rstar::RTree::new()),
            _ => RStarTree::Any(rstar::RTree::new()),
        }
    }

    pub fn reload_batch(&mut self, items: Vec<(i64, Geob)>) -> rusqlite::Result<()> {
        let items = items.into_iter().filter(|(_, geo)| is_indexable(geo));
        match self {
            Self::Any(tree) => {
                *tree = rstar::RTree::bulk_load(
                    items
                        .map(|(id, geometry)| GeometryEntry { id, geometry })
                        .collect(),
                );
            }
            Self::Point(tree) => {
                *tree = rstar::RTree::bulk_load(
                    items
                        .map(|(id, geo)| point_entry(id, geo))
                        .collect::<Result<Vec<_>, _>>()?,
                );
            }
        }

        Ok(())
    }

    pub fn insert(&mut self, id: i64, geo: Geob) -> rusqlite::Result<()> {
        if !is_indexable(&geo) {
            return Ok(());
        }

        match self {
            Self::Point(tree) => tree.insert(point_entry(id, geo)?),
            Self::Any(tree) => tree.insert(GeometryEntry { id, geometry: geo }),
        }

        Ok(())
    }

    /// The rows are collected, as the tree can be modified while they are being read.
    pub fn select(
        &self,
        srid: SRID,
        filter: Filter,
        id: Option<i64>,
    ) -> rusqlite::Result<Vec<Row>> {
        let is_id = |other: i64| id.is_none_or(|id| id == other);

        let rows = match (self, filter) {
            (Self::Point(tree), Filter::All) => tree
                .iter()
                .filter(|m| is_id(m.id))
                .map(|m| m.to_row(None))
                .collect(),
            (Self::Any(tree), Filter::All) => tree
                .iter()
                .filter(|m| is_id(m.id))
                .map(|m| m.to_row())
                .collect(),
            (_, Filter::Equal(geo) | Filter::Match(geo)) if !is_indexable(&geo) => Vec::new(),
            (Self::Point(tree), Filter::Equal(geo)) => tree
                .locate_in_envelope(geo.envelope())
                .filter(|m| is_id(m.id))
                .map(|m| m.to_row(None))
                .filter(|m| m.geometry == geo)
                .collect(),
            (Self::Any(tree), Filter::Equal(geo)) => tree
                .locate_in_envelope(geo.envelope())
                .filter(|m| is_id(m.id) && m.geometry == geo)
                .map(|m| m.to_row())
                .collect(),
            (_, Filter::Match(geo)) if geo.srid() != srid => {
                return Err(module_error("SRID does not match the index"));
            }
            (Self::Point(tree), Filter::Match(geo)) => tree
                .locate_in_envelope(geo.envelope())
                .filter(|m| is_id(m.id))
                .map(|m| m.to_row(None))
                .collect(),
            (Self::Any(tree), Filter::Match(geo)) => tree
                .locate_in_envelope(geo.envelope())
                .filter(|m| is_id(m.id))
                .map(|m| m.to_row())
                .collect(),
            (Self::Point(tree), Filter::Distance { from, min, max }) => {
                if from.srid() != srid {
                    return Err(module_error("SRID does not match the index"));
                }
                let from = to_point(&from)?;
                let origin = geo::Point::new(from.x(), from.y());
                let geographic = srid.is_geographic();

                let row = |m: &PointEntry| {
                    if !is_id(m.id) {
                        return None;
                    }
                    let point = geo::Point::new(m.point.x(), m.point.y());
                    let distance = if geographic {
                        Haversine.distance(point, origin)
                    } else {
                        Euclidean.distance(point, origin)
                    };
                    (distance >= min && distance <= max).then(|| m.to_row(Some(distance)))
                };

                let envelope = if geographic {
                    geographic_envelope(from.x(), from.y(), max)
                } else {
                    planar_envelope(from.x(), from.y(), max)
                };

                match envelope {
                    Some(envelope) => tree.locate_in_envelope(envelope).filter_map(row).collect(),
                    None => tree.iter().filter_map(row).collect(),
                }
            }
            (Self::Any(_), Filter::Distance { .. }) => {
                return Err(module_error("Distance requires an index of type point"));
            }
        };

        Ok(rows)
    }

    pub fn remove(&mut self, id: i64) {
        match self {
            RStarTree::Point(tree) => {
                tree.remove_with_selection_function(RemoveAtId(id));
            }
            RStarTree::Any(tree) => {
                tree.remove_with_selection_function(RemoveAtId(id));
            }
        }
    }

    pub fn len(&self) -> usize {
        match self {
            RStarTree::Point(tree) => tree.size(),
            RStarTree::Any(tree) => tree.size(),
        }
    }
}

struct RemoveAtId(i64);

impl<T: RTreeObject + WithId> SelectionFunction<T> for RemoveAtId {
    fn should_unpack_parent(&self, _envelope: &<T as RTreeObject>::Envelope) -> bool {
        true
    }

    fn should_unpack_leaf(&self, leaf: &T) -> bool {
        leaf.id() == self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planar_envelope_is_a_square() {
        let envelope = planar_envelope(500_000., 6_000_000., 10.).unwrap();
        assert_eq!(envelope.lower(), RStarPoint::new(499_990., 5_999_990.));
        assert_eq!(envelope.upper(), RStarPoint::new(500_010., 6_000_010.));
        assert!(planar_envelope(0., 0., f64::INFINITY).is_none());
    }

    #[test]
    fn geographic_envelope_avoids_poles() {
        assert!(geographic_envelope(0., 0., 1000.).is_some());
        assert!(geographic_envelope(0., 89.99, 10_000.).is_none());
        assert!(geographic_envelope(179.99, 0., 10_000.).is_none());
    }
}
