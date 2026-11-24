# AGENTS.md

Guidance for coding agents working in this repository.

## Overview

`geob` is a compact binary geometry format, similar to EWKB, with an EWKT-like
text form and SQLite integration. Rust, edition 2024.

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
  `cargo test -p geob --features proj,rstar,sqlite,serde` as well. SQL
  functions and the index are tested in `rusqlite-geob/tests`.
- The tree is not fully rustfmt-clean and has existing warnings. Format only
  what you touch.

## Binary format

```
byte 0      endian: 0 = big, 1 = little
bytes 1..5  SRID, u32
byte 5      geometry type, u8 (1 to 7)
bytes 6..   payload
```

- Types: 1 Point, 2 LineString, 3 Polygon, 4 MultiPoint, 5 MultiLineString,
  6 MultiPolygon, 7 Collection. These match the `GeoType` discriminants.
- Unlike EWKB, the type is one byte and the SRID is always present.
- The layout is persisted in databases. Treat any change to it as breaking.
- Values may use either endianness: read it from the header, never assume native.
- An empty point is encoded as NaN coordinates, and displayed as `POINT EMPTY`.
- Collections may nest 64 levels deep (`types/layout.rs`).
- Text form: `SRID=4326;POINT(13.2 34.2)`. The `SRID=` prefix is mandatory.

## Code layout

`geob/src`:

- `geob.rs`: `Geob`, the owned value (`Arc<[u8]>`).
- `types/`: `GeobRef` and the borrowed `*Ref` views that parse on access.
- `wkt/`: text parsing and display.
- `writer.rs`: `BinaryWriter` and `ToBytes`, used for encoding.
- `geotypes.rs` (`geo-traits`), `rstar.rs`, `sqlite.rs`, `projection.rs`
  (`proj`): feature-gated integrations.
- `binary/`: legacy and not compiled (commented out in `lib.rs`). Use `types/`.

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
- Parsers implement `udled`'s `Tokenizer` or `FromBytes`. When a type implements
  both `parse` and `eat`, keep them consistent.
- `Geob::from_bytes` validates. `from_bytes_unchecked` is for bytes already known
  to be valid, since accessors `unwrap` on malformed data.
- Declare dependencies shared between crates in the root `Cargo.toml`.
- `SpartialIndex` (sic) is part of the SQL interface. Renaming it breaks existing
  databases, so do not correct the spelling in passing.
- In SQL functions, return `rusqlite::Error` for bad input instead of panicking, and
  NULL for NULL input.
