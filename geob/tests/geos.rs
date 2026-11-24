//! Compare with geometries written by GEOS. See vectors/generate.py

use geob::Geob;

#[test]
fn matches_geos() {
    let (mut read, mut written) = (0, 0);

    for line in include_str!("vectors/geos.txt").lines() {
        if line.starts_with('#') {
            continue;
        }
        let [flavor, order, srid, wkt, hex] = line.split('|').collect::<Vec<_>>()[..] else {
            panic!("{line}");
        };

        let geos = Geob::from_hex(hex).unwrap_or_else(|err| panic!("{line}: {err}"));
        assert_eq!(geos.to_hex(), hex);
        assert_eq!(u32::from(geos.srid()).to_string(), srid, "{line}");
        read += 1;

        let parsed = Geob::from_text(&format!("SRID={srid};{wkt}")).unwrap();
        assert_eq!(parsed.kind(), geos.kind(), "{line}");

        // GEOS drops the dimensions of these
        let empty = wkt.ends_with("EMPTY");
        if empty && !wkt.starts_with("POINT") && geos.dims() != parsed.dims() {
            assert!(geos.geometry().is_empty());
            continue;
        }

        assert_eq!(geos.dims(), parsed.dims(), "{line}");
        assert_eq!(geos.to_string(), parsed.to_string(), "{line}");

        // Empty points are NaN, which is never equal
        if !empty {
            assert_eq!(geos, parsed, "{line}");
        }

        let native = if cfg!(target_endian = "little") {
            "1"
        } else {
            "0"
        };
        if order == native {
            let bytes = match flavor {
                "iso" => parsed.to_wkb(),
                _ => parsed.as_bytes().to_vec(),
            };
            assert_eq!(bytes, geos.as_bytes(), "{line}");
            written += 1;
        } else if flavor == "iso" {
            // Keeps the endianness
            assert_eq!(geos.to_wkb(), geos.as_bytes(), "{line}");
            written += 1;
        }
    }

    // All but the 12 where GEOS drops the dimensions, 4 of each
    assert_eq!((read, written), (360, 192));
}
