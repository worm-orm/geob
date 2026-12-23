//! SQL scalar functions.
//!
//! `ST_Distance`, `ST_Area` and `ST_Perimeter` measure by the SRID (see
//! [`geob::SRID::is_geographic`]). A geographic SRID is measured in meters:
//! distance on a sphere (Haversine, between points only), area and perimeter
//! on the spheroid (`ST_Area(g, false)` uses a sphere). Any other SRID,
//! including 0, is planar, in its own units, and `ST_Distance` takes any pair
//! of geometries. Everything else works on coordinates alone.

use core::fmt::{self, Write as _};

use geo::{
    Area, BoundingRect, Centroid, ChamberlainDuquetteArea, Contains, Distance, Euclidean,
    GeodesicArea, Geometry, Haversine, Intersects, Length, Within,
};
use geo_traits::to_geo::{ToGeoGeometry, ToGeoPoint};
use geob::{Geob, types::GeometryRef};
use rusqlite::{
    Connection, Error, Result,
    functions::{Context, FunctionFlags},
};

use crate::template::{Lookup, quote, replace};

const COLUMN_TRIGGER: &str = include_str!("column_trigger.sql");

fn user_error(msg: &str) -> Error {
    Error::UserFunctionError(msg.into())
}

/// Empty points have NaN coordinates
fn is_finite(coord: geo::Coord) -> bool {
    coord.x.is_finite() && coord.y.is_finite()
}

/// How a geometry is measured, by its SRID
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Metric {
    /// Longitude and latitude: meters on the earth
    Geographic,
    /// In the SRID's own units
    Planar,
}

fn measure(geo: &Geob) -> Metric {
    if geo.srid().is_geographic() {
        Metric::Geographic
    } else {
        Metric::Planar
    }
}

/// The Euclidean length of every ring. Zero for anything without an area, as in PostGIS.
fn planar_perimeter(geometry: &Geometry) -> f64 {
    let polygon = |polygon: &geo::Polygon| {
        Euclidean.length(polygon.exterior())
            + polygon
                .interiors()
                .iter()
                .map(|ring| Euclidean.length(ring))
                .sum::<f64>()
    };
    match geometry {
        Geometry::Polygon(p) => polygon(p),
        Geometry::MultiPolygon(m) => m.iter().map(polygon).sum(),
        Geometry::Rect(r) => polygon(&r.to_polygon()),
        Geometry::Triangle(t) => polygon(&t.to_polygon()),
        Geometry::GeometryCollection(c) => c.iter().map(planar_perimeter).sum(),
        _ => 0.0,
    }
}

/// Get two geometries with the same SRID, or `None` if any of them are NULL
fn get_pair(ctx: &Context<'_>) -> Result<Option<(Geob, Geob)>> {
    let (Some(a), Some(b)) = (ctx.get::<Option<Geob>>(0)?, ctx.get::<Option<Geob>>(1)?) else {
        return Ok(None);
    };

    if a.srid() != b.srid() {
        return Err(user_error("Geometries have different SRIDs"));
    }

    Ok(Some((a, b)))
}

/// Unlike getting a `Geob`, this does not accept text
fn get_wkb(ctx: &Context<'_>) -> Result<Option<Geob>> {
    let Some(bytes) = ctx.get::<Option<Vec<u8>>>(0)? else {
        return Ok(None);
    };
    Geob::from_bytes(bytes)
        .map(Some)
        .map_err(|err| Error::UserFunctionError(err.into()))
}

pub fn register_functions(conn: &Connection) -> Result<bool> {
    conn.create_scalar_function(
        "ST_FromText",
        1,
        FunctionFlags::SQLITE_DETERMINISTIC,
        |ctx| {
            let Some(text) = ctx.get::<Option<String>>(0)? else {
                return Ok(None);
            };

            Geob::from_text(&text)
                .map(Some)
                .map_err(|err| Error::UserFunctionError(err.into()))
        },
    )?;

    conn.create_scalar_function("ST_ToText", 1, FunctionFlags::SQLITE_DETERMINISTIC, |ctx| {
        let Some(geo) = ctx.get::<Option<Geob>>(0)? else {
            return Ok(None);
        };
        Ok(Some(geo.to_string()))
    })?;

    conn.create_scalar_function("ST_AsEWKB", 1, FunctionFlags::SQLITE_DETERMINISTIC, |ctx| {
        let Some(geo) = ctx.get::<Option<Geob>>(0)? else {
            return Ok(None);
        };
        Ok(Some(geo.as_bytes().to_vec()))
    })?;

    conn.create_scalar_function(
        "ST_AsBinary",
        1,
        FunctionFlags::SQLITE_DETERMINISTIC,
        |ctx| {
            let Some(geo) = ctx.get::<Option<Geob>>(0)? else {
                return Ok(None);
            };
            Ok(Some(geo.to_wkb()))
        },
    )?;

    conn.create_scalar_function(
        "ST_AsHexEWKB",
        1,
        FunctionFlags::SQLITE_DETERMINISTIC,
        |ctx| {
            let Some(geo) = ctx.get::<Option<Geob>>(0)? else {
                return Ok(None);
            };
            Ok(Some(geo.to_hex()))
        },
    )?;

    conn.create_scalar_function(
        "ST_GeomFromEWKB",
        1,
        FunctionFlags::SQLITE_DETERMINISTIC,
        |ctx| get_wkb(ctx),
    )?;

    conn.create_scalar_function(
        "ST_GeomFromWKB",
        2,
        FunctionFlags::SQLITE_DETERMINISTIC,
        |ctx| {
            let Some(mut geo) = get_wkb(ctx)? else {
                return Ok(None);
            };
            let Some(srid) = ctx.get::<Option<u32>>(1)? else {
                return Ok(None);
            };
            geo.set_srid(srid.into());
            Ok(Some(geo))
        },
    )?;

    conn.create_scalar_function(
        "ST_GetSRID",
        1,
        FunctionFlags::SQLITE_DETERMINISTIC,
        |ctx| {
            let Some(geo) = ctx.get::<Option<Geob>>(0)? else {
                return Ok(None);
            };
            Ok(Some(u32::from(geo.srid())))
        },
    )?;

    conn.create_scalar_function(
        "ST_GetType",
        1,
        FunctionFlags::SQLITE_DETERMINISTIC,
        |ctx| {
            let Some(geo) = ctx.get::<Option<Geob>>(0)? else {
                return Ok(None);
            };
            Ok(Some(geo.kind().to_string()))
        },
    )?;

    #[cfg(feature = "proj")]
    conn.create_scalar_function(
        "ST_Transform",
        2,
        FunctionFlags::SQLITE_DETERMINISTIC,
        |ctx| {
            let Some(geo) = ctx.get::<Option<Geob>>(0)? else {
                return Ok(None);
            };
            let Some(srid) = ctx.get::<Option<u32>>(1)? else {
                return Ok(None);
            };

            if srid == u32::from(geo.srid()) {
                return Ok(Some(geo));
            }

            geo.try_project_into(srid)
                .map(Some)
                .map_err(|err| Error::UserFunctionError(err.into()))
        },
    )?;

    conn.create_scalar_function(
        "ST_Distance",
        2,
        FunctionFlags::SQLITE_DETERMINISTIC,
        |ctx| {
            let Some((a, b)) = get_pair(ctx)? else {
                return Ok(None);
            };

            if measure(&a) == Metric::Planar {
                let a = a.geometry().to_geometry();
                let b = b.geometry().to_geometry();
                return Ok(Some(Euclidean.distance(&a, &b)));
            }

            match (a.geometry(), b.geometry()) {
                (GeometryRef::Point(a), GeometryRef::Point(b)) => {
                    Ok(Some(Haversine.distance(a.to_point(), b.to_point())))
                }
                _ => Err(user_error(
                    "ST_Distance in a geographic SRID only supports POINT geometries",
                )),
            }
        },
    )?;

    conn.create_scalar_function("ST_Within", 2, FunctionFlags::SQLITE_DETERMINISTIC, |ctx| {
        let Some((a, b)) = get_pair(ctx)? else {
            return Ok(None);
        };

        let a = a.geometry().to_geometry();
        let b = b.geometry().to_geometry();

        Ok(Some(a.is_within(&b)))
    })?;

    conn.create_scalar_function(
        "ST_Contains",
        2,
        FunctionFlags::SQLITE_DETERMINISTIC,
        |ctx| {
            let Some((a, b)) = get_pair(ctx)? else {
                return Ok(None);
            };

            let a = a.geometry().to_geometry();
            let b = b.geometry().to_geometry();

            Ok(Some(a.contains(&b)))
        },
    )?;

    conn.create_scalar_function(
        "ST_Intersects",
        2,
        FunctionFlags::SQLITE_DETERMINISTIC,
        |ctx| {
            let Some((a, b)) = get_pair(ctx)? else {
                return Ok(None);
            };

            let a = a.geometry().to_geometry();
            let b = b.geometry().to_geometry();

            Ok(Some(a.intersects(&b)))
        },
    )?;

    conn.create_scalar_function(
        "ST_Envelope",
        1,
        FunctionFlags::SQLITE_DETERMINISTIC,
        |ctx| {
            let Some(geo) = ctx.get::<Option<Geob>>(0)? else {
                return Ok(None);
            };

            Ok(geo
                .geometry()
                .to_geometry()
                .bounding_rect()
                .filter(|m| is_finite(m.min()) && is_finite(m.max()))
                .map(|m| Geob::from_geo_type(&m.to_polygon(), geo.srid())))
        },
    )?;

    conn.create_scalar_function("ST_AddColumn", 3, FunctionFlags::SQLITE_DIRECTONLY, |ctx| {
        let table: String = ctx.get(0)?;
        let column: String = ctx.get(1)?;
        let srid: u32 = ctx.get(2)?;

        let sql = replace(
            COLUMN_TRIGGER,
            &AddColumn {
                table: &table,
                column: &column,
                srid,
            },
        )
        .map_err(|err| Error::UserFunctionError(err.into()))?;

        unsafe { ctx.get_connection()?.execute_batch(&sql) }?;

        Ok(true)
    })?;

    conn.create_scalar_function("ST_Area", 1, FunctionFlags::SQLITE_DETERMINISTIC, |ctx| {
        let Some(geo) = ctx.get::<Option<Geob>>(0)? else {
            return Ok(None);
        };
        let metric = measure(&geo);
        let geo = geo.geometry().to_geometry();
        Ok(Some(match metric {
            Metric::Geographic => geo.geodesic_area_signed().abs(),
            Metric::Planar => geo.unsigned_area(),
        }))
    })?;

    conn.create_scalar_function("ST_Area", 2, FunctionFlags::SQLITE_DETERMINISTIC, |ctx| {
        let Some(geo) = ctx.get::<Option<Geob>>(0)? else {
            return Ok(None);
        };
        let Some(accurate) = ctx.get::<Option<bool>>(1)? else {
            return Ok(None);
        };

        let metric = measure(&geo);
        let geo = geo.geometry().to_geometry();

        if metric == Metric::Planar {
            return Ok(Some(geo.unsigned_area()));
        }

        let area = if accurate {
            geo.geodesic_area_signed()
        } else {
            geo.chamberlain_duquette_signed_area()
        };

        // The sign only tells the winding order
        Ok(Some(area.abs()))
    })?;

    conn.create_scalar_function(
        "ST_Perimeter",
        1,
        FunctionFlags::SQLITE_DETERMINISTIC,
        |ctx| {
            let Some(geo) = ctx.get::<Option<Geob>>(0)? else {
                return Ok(None);
            };
            let metric = measure(&geo);
            let geo = geo.geometry().to_geometry();
            Ok(Some(match metric {
                Metric::Geographic => geo.geodesic_perimeter(),
                Metric::Planar => planar_perimeter(&geo),
            }))
        },
    )?;

    conn.create_scalar_function(
        "ST_Centroid",
        1,
        FunctionFlags::SQLITE_DETERMINISTIC,
        |ctx| {
            let Some(geo) = ctx.get::<Option<Geob>>(0)? else {
                return Ok(None);
            };
            let point = geo.geometry().to_geometry().centroid();

            Ok(point
                .filter(|m| is_finite(m.0))
                .map(|m| Geob::new_point(geo.srid(), m.x(), m.y()).unwrap()))
        },
    )?;

    Ok(true)
}

struct AddColumn<'a> {
    table: &'a str,
    column: &'a str,
    srid: u32,
}

impl<'a> Lookup for AddColumn<'a> {
    fn replace(&self, name: &str, output: &mut String) -> core::fmt::Result {
        match name {
            "name" => {
                write!(
                    output,
                    "{}_{}_geob_trigger",
                    quote(self.table),
                    quote(self.column)
                )?;
            }
            "table" => {
                output.push_str(&quote(self.table));
            }
            "column" => {
                output.push_str(&quote(self.column));
            }
            "srid" => {
                write!(output, "{}", self.srid)?;
            }
            _ => return Err(fmt::Error),
        }

        Ok(())
    }
}
