use crate::Geob;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RStarPoint {
    x: f64,
    y: f64,
}

impl RStarPoint {
    pub fn new(x: f64, y: f64) -> RStarPoint {
        RStarPoint { x, y }
    }

    pub fn x(&self) -> f64 {
        self.x
    }

    pub fn y(&self) -> f64 {
        self.y
    }
}

impl rstar::Point for RStarPoint {
    type Scalar = f64;

    const DIMENSIONS: usize = 2;

    fn generate(mut generator: impl FnMut(usize) -> Self::Scalar) -> Self {
        Self::new(generator(0), generator(1))
    }

    fn nth(&self, index: usize) -> Self::Scalar {
        match index {
            0 => self.x,
            1 => self.y,
            _ => unreachable!(),
        }
    }
    fn nth_mut(&mut self, index: usize) -> &mut Self::Scalar {
        match index {
            0 => &mut self.x,
            1 => &mut self.y,
            _ => unreachable!(),
        }
    }
}

// impl rstar::PointDistance for RStarPoint {
//     fn distance_2(
//         &self,
//         point: &<Self::Envelope as rstar::Envelope>::Point,
//     ) -> <<Self::Envelope as rstar::Envelope>::Point as rstar::Point>::Scalar {
//         geo_types::Point::new(self.x, self.y).distance_2(&geo_types::Point::new(point.x, point.y))
//     }
// }

impl rstar::RTreeObject for Geob {
    type Envelope = rstar::AABB<RStarPoint>;

    fn envelope(&self) -> Self::Envelope {
        let rect = self.geometry().bbox();

        // Empty geometries have no extent. The negated comparison also catches NaN
        if !(rect.min_x() <= rect.max_x() && rect.min_y() <= rect.max_y()) {
            return rstar::Envelope::new_empty();
        }

        rstar::AABB::from_corners(
            RStarPoint::new(rect.min_x(), rect.min_y()),
            RStarPoint::new(rect.max_x(), rect.max_y()),
        )
    }
}
