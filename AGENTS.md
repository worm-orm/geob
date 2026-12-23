# AGENTS.md

Guidance for coding agents working in this repository.

## Overview

`geob` is a library for geometries stored as EWKB, with EWKT as text form, and SQLite integration. Rust, edition 2024.

| Crate | Purpose |
| --- | --- |
| `geob` | Core format: parsing, writing, WKT, conversions. `#![no_std]` + `alloc`. |
| `rusqlite-geob` | `ST_*` SQL functions and the `SpartialIndex` virtual table, for `rusqlite`. |
| `sqlite-geob` | Loadable SQLite extension entry point. Not listed in `workspace.members`. |

## Commands

```sh
cargo check -p geob                                  # no features
cargo check -p geob --features rstar,sqlite,serde
cargo check -p rusqlite-geob --all-targets
cargo test --workspace
cargo run -p rusqlite-geob --example sqlite
cargo run -p geob --features proj,rstar --example geob
```

- `geob` has no default features. Check both the bare build and the relevant
  features when changing it; a workspace build enables several through
  `rusqlite-geob` and can hide missing `cfg`s.
- The `proj` feature pulls in `proj-sys`, a native dependency. It has been built
  without PROJ being visible to `pkg-config`.
- The `geob` example requires `proj` and `rstar`.
- `sqlite-geob` cannot currently be built in place, because it is inside the
  workspace directory without being a member.
- Format tests are in `geob/tests/format.rs`; some need features, so run
  `cargo test -p geob --features proj,rstar,sqlite,serde,postgres` as well. SQL
  functions and the index are tested in `rusqlite-geob/tests`.
- `geob/tests/geos.rs` compares with vectors from GEOS. Regenerate them with
  `geob/tests/vectors/generate.py`, which needs Shapely.
- The `postgres` feature converts PostGIS `geometry` and `geography`, and `bytea`.
  `tests/postgres.rs` has an ignored test against a live database.
- The tree is not fully rustfmt-clean and has existing warnings. Format only
  what you touch.

## Binary format

EWKB, as used by PostGIS for exchange:

```
u8   endian: 0 = big, 1 = little
u32  type | 0x80000000 (Z) | 0x40000000 (M) | 0x20000000 (SRID)
u32  SRID, only if flagged
...  payload
```

- Types: 1 Point, 2 LineString, 3 Polygon, 4 MultiPoint, 5 MultiLineString,
  6 MultiPolygon, 7 Collection. These match the `GeoType` discriminants.
- Elements of Multi* and collections have their own header; polygon rings do not.
- Plain WKB and ISO WKB are also accepted, and bytes are kept as received. Use
  `types/header.rs` instead of fixed offsets, and never assume endianness:
  nested geometries can differ from the outer.
- Written values are native endian, without SRID if 0 or nested (`types/encode.rs`).
- `types/layout.rs` decides what is valid: matching nested types, dimensions and
  SRID, no trailing bytes, at most 64 nested collections.
- An empty point has NaN in all ordinates.
- Z and M are preserved, but spatial functions, bounding boxes, projection and
  the index only use X and Y. Computed geometries are XY.
- Text form is EWKT: `SRID=4326;POINT(1 2 3)`, with optional `SRID=`.
- The format before 0.2 is not supported.

## Measures

`ST_Distance`, `ST_Area`, `ST_Perimeter` and the index's `distance` column
follow the SRID, as PostGIS does, decided by `SRID::is_geographic`:

- Geographic (4326, 4258, 4269, 4267, 4019, 4030): meters. Distance is
  Haversine and needs two points; area and perimeter are on the spheroid.
- Any other SRID, including 0: planar, in the SRID's own units. Distance takes
  any geometries, and perimeter is 0 for anything without an area.

A WKT value without `SRID=` is therefore planar. Before this, every measure
was geodesic.

## Code layout

`geob/src`:

- `geob.rs`: `Geob`, the owned value (`Arc<[u8]>`).
- `types/`: `GeobRef` and the borrowed `*Ref` views that parse on access.
- `wkt/`: text parsing and display.
- `writer.rs`: `BinaryWriter` and `ToBytes`, used for encoding.
- `geotypes.rs` (`geo-traits`), `rstar.rs`, `sqlite.rs`, `postgres.rs`, `projection.rs`
  (`proj`): feature-gated integrations.

`rusqlite-geob/src`:

- `functions.rs`: SQL scalar functions.
- `index/`: the virtual table, backed by an in-memory `rstar` tree that is
  rebuilt from the source table on connect and kept in sync by triggers. It is
  not transactional: rolled back writes stay in the tree until reconnect.
  Panics in virtual table callbacks abort the process.
- `*.sql` with `template.rs`: trigger templates using `${name}` placeholders.
  Substitution is raw text: escape identifiers with `quote`.

## Conventions

- Keep `geob` `no_std`: use `core` and `alloc`, not `std`.
- Text parsers use `udled`. Binary parsing does not.
- `Geob::from_bytes` validates. `from_bytes_unchecked` is for bytes already known
  to be valid, since accessors `unwrap` on malformed data.
- Declare dependencies shared between crates in the root `Cargo.toml`.
- `SpartialIndex` (sic) is part of the SQL interface. Renaming it breaks existing
  databases, so do not correct the spelling in passing.
- In SQL functions, return `rusqlite::Error` for bad input instead of panicking, and
  NULL for NULL input.
