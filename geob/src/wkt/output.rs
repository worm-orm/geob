use alloc::vec::Vec;
use byteorder::{BigEndian, LittleEndian};
use udled::bytes::Endian;

use crate::{
    GeoType, SRID,
    types::header::{Dims, Flavor, Header},
    writer::{BinaryWriter, ToBytes},
};

/// The dimensions are not known until the first tag or coordinate,
/// so headers are patched when done.
pub struct Output {
    bytes: Vec<u8>,
    endian: Endian,
    srid: Option<SRID>,
    dims: Option<Dims>,
    headers: Vec<(usize, GeoType)>,
    /// End of empty points written before the dimensions were known
    empty_points: Vec<usize>,
}

impl Output {
    pub fn new(endian: Endian, srid: SRID) -> Output {
        Output {
            bytes: Vec::new(),
            endian,
            srid: (srid != SRID::UNKNOWN).then_some(srid),
            dims: None,
            headers: Vec::new(),
            empty_points: Vec::new(),
        }
    }

    pub fn header(&mut self, ty: GeoType) {
        self.headers.push((self.bytes.len(), ty));
        let header = Header {
            endian: self.endian,
            ty,
            dims: Dims::Xy,
            // Only the outermost
            srid: self.srid.filter(|_| self.headers.len() == 1),
        };
        let Ok(()) = header.write(&mut self.bytes, Flavor::Extended);
    }

    /// All parts of a geometry must have the same dimensions.
    /// Returns false if that is not the case.
    pub fn set_dims(&mut self, dims: Dims) -> bool {
        *self.dims.get_or_insert(dims) == dims
    }

    /// Returns false if the number of ordinates is invalid
    pub fn coord(&mut self, ordinates: &[f64]) -> bool {
        let dims = match (self.dims, ordinates.len()) {
            (Some(dims), _) => dims,
            (None, 2) => Dims::Xy,
            (None, 3) => Dims::Xyz,
            (None, 4) => Dims::Xyzm,
            _ => return false,
        };

        if ordinates.len() != dims.len() {
            return false;
        }

        self.dims = Some(dims);
        for m in ordinates {
            let Ok(()) = m.write(&mut self.bytes, self.endian);
        }
        true
    }

    pub fn empty_point(&mut self) {
        let len = self.dims.map_or(2, Dims::len);
        for _ in 0..len {
            let Ok(()) = f64::NAN.write(&mut self.bytes, self.endian);
        }
        if self.dims.is_none() {
            self.empty_points.push(self.bytes.len());
        }
    }

    /// Reserve space for a length. To be used with [`Output::end_list`].
    pub fn begin_list(&mut self) -> usize {
        let pos = self.bytes.len();
        let Ok(()) = 0u32.write(&mut self.bytes, self.endian);
        pos
    }

    pub fn end_list(&mut self, pos: usize, len: u32) {
        self.patch(pos, len);
    }

    fn patch(&mut self, pos: usize, value: u32) {
        let Ok(()) = match self.endian {
            Endian::Big => self.bytes.write_u32_at::<BigEndian>(pos, value),
            Endian::Lt => self.bytes.write_u32_at::<LittleEndian>(pos, value),
        };
    }

    pub fn finish(mut self) -> Vec<u8> {
        let dims = self.dims.unwrap_or_default();

        for (i, (pos, ty)) in core::mem::take(&mut self.headers).into_iter().enumerate() {
            let srid = i == 0 && self.srid.is_some();
            let code = Header::type_code(ty, dims, srid, Flavor::Extended);
            self.patch(pos + 1, code);
        }

        if dims == Dims::Xy || self.empty_points.is_empty() {
            return self.bytes;
        }

        let mut output = Vec::with_capacity(self.bytes.len());
        let mut start = 0;
        for end in self.empty_points {
            output.extend_from_slice(&self.bytes[start..end]);
            for _ in 2..dims.len() {
                let Ok(()) = f64::NAN.write(&mut output, self.endian);
            }
            start = end;
        }
        output.extend_from_slice(&self.bytes[start..]);
        output
    }
}
