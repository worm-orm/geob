use core::fmt;

use alloc::vec::Vec;
use udled::bytes::Endian;

use crate::{
    types::{header::Dims, layout},
    util::read_f64,
};

#[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
pub struct Coord {
    x: f64,
    y: f64,
}

impl Coord {
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub fn x(&self) -> f64 {
        self.x
    }

    pub fn y(&self) -> f64 {
        self.y
    }
}

impl From<CoordRef<'_>> for Coord {
    fn from(value: CoordRef<'_>) -> Self {
        Self {
            x: value.x(),
            y: value.y(),
        }
    }
}

#[derive(Clone, Copy)]
pub struct CoordRef<'a> {
    data: &'a [u8],
    endian: Endian,
    dims: Dims,
}

impl<'a> CoordRef<'a> {
    pub(crate) fn new(data: &'a [u8], endian: Endian, dims: Dims) -> CoordRef<'a> {
        CoordRef { data, endian, dims }
    }

    pub fn dims(&self) -> Dims {
        self.dims
    }

    #[inline]
    pub fn x(&self) -> f64 {
        read_f64(self.data, self.endian)
    }

    #[inline]
    pub fn y(&self) -> f64 {
        read_f64(&self.data[8..], self.endian)
    }

    pub fn z(&self) -> Option<f64> {
        self.dims.has_z().then(|| self.ordinate(2))
    }

    pub fn m(&self) -> Option<f64> {
        self.dims
            .has_m()
            .then(|| self.ordinate(self.dims.len() - 1))
    }

    /// The ordinates, in the order X, Y, Z, M
    pub fn ordinates(&self) -> impl Iterator<Item = f64> + 'a {
        let this = *self;
        (0..self.dims.len()).map(move |i| this.ordinate(i))
    }

    /// An empty point is encoded as NaN in all ordinates
    pub fn is_empty(&self) -> bool {
        self.ordinates().all(f64::is_nan)
    }

    pub(crate) fn ordinate(&self, idx: usize) -> f64 {
        assert!(idx < self.dims.len(), "invalid ordinate");
        read_f64(&self.data[idx * 8..], self.endian)
    }
}

impl<'a> PartialEq for CoordRef<'a> {
    fn eq(&self, other: &Self) -> bool {
        self.dims == other.dims && self.ordinates().eq(other.ordinates())
    }
}

impl<'a> fmt::Debug for CoordRef<'a> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut f = f.debug_struct("CoordRef");
        f.field("x", &self.x()).field("y", &self.y());
        if let Some(z) = self.z() {
            f.field("z", &z);
        }
        if let Some(m) = self.m() {
            f.field("m", &m);
        }
        f.finish()
    }
}

#[derive(Clone, PartialEq, PartialOrd, Debug)]
pub struct CoordSeq {
    points: Vec<Coord>,
}

impl CoordSeq {
    pub fn new(points: Vec<Coord>) -> Self {
        Self { points }
    }

    pub fn len(&self) -> usize {
        self.points.len()
    }

    pub fn get(&self, idx: usize) -> Option<&Coord> {
        self.points.get(idx)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Coord> {
        self.points.iter()
    }
}

// Bytecode: len(u32) 0..len(coord)
#[derive(Clone, Copy)]
pub struct CoordSeqRef<'a> {
    data: &'a [u8],
    endian: Endian,
    dims: Dims,
}

impl<'a> CoordSeqRef<'a> {
    pub(crate) fn new(data: &'a [u8], endian: Endian, dims: Dims) -> CoordSeqRef<'a> {
        CoordSeqRef { data, endian, dims }
    }

    pub fn dims(&self) -> Dims {
        self.dims
    }

    pub fn len(&self) -> usize {
        layout::count(self.data, self.endian).unwrap_or_default()
    }

    pub fn get(&self, idx: usize) -> Option<CoordRef<'a>> {
        if idx >= self.len() {
            return None;
        }

        let start = layout::LEN + idx * self.dims.size();
        let data = self.data.get(start..start + self.dims.size())?;
        Some(CoordRef::new(data, self.endian, self.dims))
    }

    pub fn iter(&self) -> CoordSeqIter<'a> {
        CoordSeqIter {
            seg: *self,
            len: self.len(),
            idx: 0,
        }
    }
}

impl<'a> PartialEq for CoordSeqRef<'a> {
    fn eq(&self, other: &Self) -> bool {
        self.dims == other.dims && self.iter().eq(other.iter())
    }
}

impl<'a> fmt::Debug for CoordSeqRef<'a> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

pub struct CoordSeqIter<'a> {
    seg: CoordSeqRef<'a>,
    len: usize,
    idx: usize,
}

impl<'a> Iterator for CoordSeqIter<'a> {
    type Item = CoordRef<'a>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.idx == self.len {
            return None;
        }

        let next = self.seg.get(self.idx);

        self.idx += 1;

        next
    }
}

#[derive(Clone, PartialEq, PartialOrd, Debug)]
pub struct MultiCoordSeq {
    segments: Vec<CoordSeq>,
}

impl MultiCoordSeq {
    pub fn new(segments: Vec<CoordSeq>) -> Self {
        Self { segments }
    }

    pub fn len(&self) -> usize {
        self.segments.len()
    }

    pub fn get(&self, idx: usize) -> Option<&CoordSeq> {
        self.segments.get(idx)
    }

    pub fn iter(&self) -> impl Iterator<Item = &CoordSeq> {
        self.segments.iter()
    }
}

impl From<MultiCoordSeqRef<'_>> for MultiCoordSeq {
    fn from(value: MultiCoordSeqRef<'_>) -> Self {
        let segments = value
            .iter()
            .map(|m| CoordSeq::new(m.iter().map(Coord::from).collect()))
            .collect();

        Self { segments }
    }
}

// Bytecode: len(u32) 0..len(coordseq)
#[derive(Clone, Copy)]
pub struct MultiCoordSeqRef<'a> {
    data: &'a [u8],
    endian: Endian,
    dims: Dims,
}

impl<'a> MultiCoordSeqRef<'a> {
    pub(crate) fn new(data: &'a [u8], endian: Endian, dims: Dims) -> MultiCoordSeqRef<'a> {
        MultiCoordSeqRef { data, endian, dims }
    }

    pub fn dims(&self) -> Dims {
        self.dims
    }

    pub fn len(&self) -> usize {
        layout::count(self.data, self.endian).unwrap_or_default()
    }

    pub fn get(&self, idx: usize) -> Option<CoordSeqRef<'a>> {
        self.iter().nth(idx)
    }

    pub fn iter(&self) -> MultiCoordSeqIter<'a> {
        MultiCoordSeqIter {
            rest: self.data.get(layout::LEN..).unwrap_or_default(),
            endian: self.endian,
            dims: self.dims,
            remaining: self.len(),
        }
    }
}

impl<'a> fmt::Debug for MultiCoordSeqRef<'a> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl<'a> PartialEq for MultiCoordSeqRef<'a> {
    fn eq(&self, other: &Self) -> bool {
        self.dims == other.dims && self.iter().eq(other.iter())
    }
}

pub struct MultiCoordSeqIter<'a> {
    rest: &'a [u8],
    endian: Endian,
    dims: Dims,
    remaining: usize,
}

impl<'a> Iterator for MultiCoordSeqIter<'a> {
    type Item = CoordSeqRef<'a>;
    fn next(&mut self) -> Option<Self::Item> {
        self.remaining = self.remaining.checked_sub(1)?;
        let size = layout::coord_seq(self.rest, self.endian, self.dims)?;
        let (data, rest) = self.rest.split_at(size);
        self.rest = rest;
        Some(CoordSeqRef::new(data, self.endian, self.dims))
    }
}
