use alloc::fmt;

use crate::types::{coords::CoordRef, header::Dims};

#[derive(Clone, Copy, PartialEq)]
#[repr(transparent)]
pub struct PointRef<'a>(pub(crate) CoordRef<'a>);

impl<'a> PointRef<'a> {
    pub fn dims(&self) -> Dims {
        self.0.dims()
    }

    pub fn coord(&self) -> CoordRef<'a> {
        self.0
    }

    pub fn x(&self) -> f64 {
        self.0.x()
    }

    pub fn y(&self) -> f64 {
        self.0.y()
    }

    pub fn z(&self) -> Option<f64> {
        self.0.z()
    }

    pub fn m(&self) -> Option<f64> {
        self.0.m()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl<'a> fmt::Debug for PointRef<'a> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("PointRef").field(&self.0).finish()
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Point {
    x: f64,
    y: f64,
}

impl Point {
    pub fn new(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    pub fn x(&self) -> f64 {
        self.x
    }

    pub fn y(&self) -> f64 {
        self.y
    }
}
