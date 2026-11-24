"""Generate geos.txt with Shapely: python3 generate.py > geos.txt

Columns: flavor, byte order, SRID, WKT, hexadecimal WKB
"""
import sys
import shapely

SHAPES = [
    ("POINT", "({0})"),
    ("POINT", "EMPTY"),
    ("LINESTRING", "({0}, {1})"),
    ("LINESTRING", "EMPTY"),
    ("POLYGON", "(({0}, {1}, {2}, {0}), ({3}, {4}, {5}, {3}))"),
    ("POLYGON", "EMPTY"),
    ("MULTIPOINT", "(({0}), ({1}))"),
    ("MULTIPOINT", "EMPTY"),
    ("MULTILINESTRING", "(({0}, {1}), ({2}, {3}, {4}))"),
    ("MULTILINESTRING", "EMPTY"),
    ("MULTIPOLYGON", "((({0}, {1}, {2}, {0}), ({3}, {4}, {5}, {3})), (({1}, {2}, {3}, {1})))"),
    ("MULTIPOLYGON", "EMPTY"),
    ("GEOMETRYCOLLECTION", "EMPTY"),
]
XY = [(0, 0), (10.5, 0), (10, -10.25), (1, 2), (3, 2), (3, 1e-7)]
DIMS = {"": 2, "Z": 3, "M": 3, "ZM": 4}


def wkts(tag, n):
    coords = [" ".join(map(str, (x, y, i + 0.5, -i)[:n])) for i, (x, y) in enumerate(XY)]
    items = [f"{ty} {tag} {body.format(*coords)}" for ty, body in SHAPES]
    yield from items
    inner = [m for m in items if "EMPTY" not in m]
    yield f"GEOMETRYCOLLECTION {tag} ({', '.join(inner)})"
    yield f"GEOMETRYCOLLECTION {tag} (GEOMETRYCOLLECTION {tag} ({inner[0]}), {inner[1]})"


def main():
    print("# shapely", shapely.__version__, "GEOS", ".".join(map(str, shapely.geos_version)))
    for tag, n in DIMS.items():
        for wkt in wkts(tag, n):
            for flavor in ("extended", "iso"):
                for order in (1, 0):
                    for srid in (0, 4326) if flavor == "extended" else (0,):
                        try:
                            geo = shapely.set_srid(shapely.from_wkt(wkt), srid)
                            out = shapely.to_wkb(geo, hex=True, flavor=flavor, byte_order=order,
                                                 include_srid=srid != 0, output_dimension=n)
                        except Exception as err:
                            print("skip", wkt, flavor, err, file=sys.stderr)
                            continue
                        print(flavor, order, srid, wkt, out, sep="|")


main()
