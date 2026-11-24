use alloc::fmt;

use crate::types::{
    CoordRef,
    coords::{CoordSeqIter, CoordSeqRef},
    header::Dims,
};

#[derive(Clone, Copy, PartialEq)]
#[repr(transparent)]
pub struct LineStringRef<'a>(pub(crate) CoordSeqRef<'a>);

impl<'a> fmt::Debug for LineStringRef<'a> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("LineStringRef")
            .field("coords", &self.0)
            .finish()
    }
}

impl<'a> LineStringRef<'a> {
    pub fn dims(&self) -> Dims {
        self.0.dims()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn get(&self, idx: usize) -> Option<CoordRef<'a>> {
        self.0.get(idx)
    }

    pub fn iter(&self) -> CoordSeqIter<'a> {
        self.0.iter()
    }
}
