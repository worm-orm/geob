use udled::bytes::Endian;

use crate::{
    GeoType, SRID,
    util::{get_endian, read_u32},
    writer::{BinaryWriter, ToBytes},
};

const Z_FLAG: u32 = 0x8000_0000;
const M_FLAG: u32 = 0x4000_0000;
const SRID_FLAG: u32 = 0x2000_0000;

/// The dimensions of a coordinate
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum Dims {
    #[default]
    Xy,
    Xyz,
    Xym,
    Xyzm,
}

impl Dims {
    pub const fn new(z: bool, m: bool) -> Dims {
        match (z, m) {
            (false, false) => Dims::Xy,
            (true, false) => Dims::Xyz,
            (false, true) => Dims::Xym,
            (true, true) => Dims::Xyzm,
        }
    }

    pub const fn has_z(self) -> bool {
        matches!(self, Dims::Xyz | Dims::Xyzm)
    }

    pub const fn has_m(self) -> bool {
        matches!(self, Dims::Xym | Dims::Xyzm)
    }

    /// Number of ordinates
    pub const fn len(self) -> usize {
        2 + self.has_z() as usize + self.has_m() as usize
    }

    /// Size of an encoded coordinate
    pub(crate) const fn size(self) -> usize {
        self.len() * size_of::<f64>()
    }
}

/// How dimensions are encoded
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Flavor {
    /// EWKB: Flags in the high bits
    Extended,
    /// ISO WKB: Offsets of 1000 (Z), 2000 (M) or 3000 (ZM). Has no SRID
    Iso,
}

/// The header of a EWKB, WKB or ISO WKB geometry
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Header {
    pub endian: Endian,
    pub ty: GeoType,
    pub dims: Dims,
    pub srid: Option<SRID>,
}

impl Header {
    pub fn parse(bytes: &[u8]) -> Option<Header> {
        let endian = get_endian(*bytes.first()?)?;
        let code = read_u32(bytes.get(1..5)?, endian);
        let base = code & !(Z_FLAG | M_FLAG | SRID_FLAG);

        let (iso_z, iso_m) = match base / 1000 {
            0 => (false, false),
            1 => (true, false),
            2 => (false, true),
            3 => (true, true),
            _ => return None,
        };

        let ty = GeoType::from_u8((base % 1000).try_into().ok()?)?;
        let dims = Dims::new(iso_z || code & Z_FLAG != 0, iso_m || code & M_FLAG != 0);
        let srid = if code & SRID_FLAG != 0 {
            Some(read_u32(bytes.get(5..9)?, endian).into())
        } else {
            None
        };

        Some(Header {
            endian,
            ty,
            dims,
            srid,
        })
    }

    /// Encoded length
    pub fn len(&self) -> usize {
        if self.srid.is_some() { 9 } else { 5 }
    }

    pub fn type_code(ty: GeoType, dims: Dims, srid: bool, flavor: Flavor) -> u32 {
        let mut code = ty as u32;
        match flavor {
            Flavor::Extended => {
                if dims.has_z() {
                    code |= Z_FLAG;
                }
                if dims.has_m() {
                    code |= M_FLAG;
                }
                if srid {
                    code |= SRID_FLAG;
                }
            }
            Flavor::Iso => {
                code += 1000 * dims.has_z() as u32 + 2000 * dims.has_m() as u32;
            }
        }
        code
    }

    pub fn write<W: BinaryWriter>(&self, out: &mut W, flavor: Flavor) -> Result<(), W::Error> {
        self.endian.write(out, self.endian)?;
        let srid = self.srid.filter(|_| flavor == Flavor::Extended);
        Self::type_code(self.ty, self.dims, srid.is_some(), flavor).write(out, self.endian)?;
        if let Some(srid) = srid {
            srid.write(out, self.endian)?;
        }
        Ok(())
    }
}
