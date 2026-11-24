use core::fmt;

use udled::bytes::Endian;

use crate::types::{
    GeometryRef, LineStringRef, PointRef, PolygonRef,
    header::{Dims, Header},
    layout,
};

// Bytecode: len(u32) 0..len(geometry)
#[derive(Clone, Copy)]
struct GeometryList<'a> {
    data: &'a [u8],
    endian: Endian,
    dims: Dims,
}

impl<'a> GeometryList<'a> {
    fn len(&self) -> usize {
        layout::count(self.data, self.endian).unwrap_or_default()
    }

    fn get(&self, idx: usize) -> Option<GeometryRef<'a>> {
        self.iter().nth(idx)
    }

    fn iter(&self) -> GeometryIter<'a> {
        GeometryIter {
            rest: self.data.get(layout::LEN..).unwrap_or_default(),
            remaining: self.len(),
        }
    }
}

struct GeometryIter<'a> {
    rest: &'a [u8],
    remaining: usize,
}

impl<'a> Iterator for GeometryIter<'a> {
    type Item = GeometryRef<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        self.remaining = self.remaining.checked_sub(1)?;
        let size = layout::nested(self.rest)?;
        let (data, rest) = self.rest.split_at(size);
        self.rest = rest;
        GeometryRef::new(data)
    }
}

macro_rules! list {
    ($name: ident, $item: ident, $pattern: pat => $value: expr) => {
        #[derive(Clone, Copy)]
        pub struct $name<'a>(GeometryList<'a>);

        impl<'a> $name<'a> {
            pub(crate) fn new(data: &'a [u8], header: &Header) -> Self {
                Self(GeometryList {
                    data,
                    endian: header.endian,
                    dims: header.dims,
                })
            }

            pub fn dims(&self) -> Dims {
                self.0.dims
            }

            pub fn len(&self) -> usize {
                self.0.len()
            }

            pub fn get(&self, idx: usize) -> Option<$item<'a>> {
                self.0.get(idx).and_then(Self::cast)
            }

            pub fn iter(&self) -> impl Iterator<Item = $item<'a>> + 'a {
                self.0.iter().filter_map(Self::cast)
            }

            fn cast(geometry: GeometryRef<'a>) -> Option<$item<'a>> {
                #[allow(unreachable_patterns)]
                match geometry {
                    $pattern => Some($value),
                    _ => None,
                }
            }
        }

        impl<'a> fmt::Debug for $name<'a> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(stringify!($name))?;
                f.debug_list().entries(self.iter()).finish()
            }
        }

        impl<'a> PartialEq for $name<'a> {
            fn eq(&self, other: &Self) -> bool {
                self.dims() == other.dims() && self.iter().eq(other.iter())
            }
        }
    };
}

list!(MultiPointRef, PointRef, GeometryRef::Point(m) => m);
list!(MultiLineStringRef, LineStringRef, GeometryRef::LineString(m) => m);
list!(MultiPolygonRef, PolygonRef, GeometryRef::Polygon(m) => m);
list!(CollectionRef, GeometryRef, m => m);
