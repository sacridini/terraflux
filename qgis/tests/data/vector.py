# SPDX-License-Identifier: GPL-3.0-or-later
"""The data of the tools of vector layers."""

import numpy as np
from every_tool import N, c, r, smooth


def build(t):
    values = t.raster("values", r + c)
    classes = t.raster("classes", np.where(smooth(1) > 0, 2, 1), "byte")
    areas = t.layer("Polygon", [(t.box(5, 5, 25, 25), ["a", "x", 1.0]), (t.box(25, 5, 45, 25), ["b", "x", 2.0]),
                                (t.box(5, 25, 25, 45), ["c", "y", 3.0])],
                    "&field=name:string&field=kind:string&field=weight:double")
    mask = t.layer("Polygon", [(t.box(15, 15, 35, 35), [])])
    points = t.layer("Point", [(t.point(10, 10), ["x", 1.0]), (t.point(12, 11), ["x", 2.0]),
                               (t.point(14, 16), ["x", 3.0]), (t.point(30, 12), ["y", 1.0]),
                               (t.point(40, 40), ["y", 2.0]), (t.point(20, 30), ["y", 5.0])],
                     "&field=kind:string&field=weight:double")
    lines = t.layer("LineString", [(t.line((2, 15), (58, 15)), ["road"]), (t.line((35, 2), (35, 50), (50, 55)), ["river"])],
                    "&field=name:string")
    # (the left polygon lacks the vertex where the two on the right meet)
    uneven = t.layer("Polygon", [(t.box(5, 5, 25, 45), []), (t.box(25, 5, 45, 25), []), (t.box(25, 25, 45, 45), [])])
    table = t.table("rows", ["number", "note", "x", "y"],
                    [[1, "first", 200500.0, 7499500.0], [2, "second", 201500.0, 7498500.0],
                     [3, "third", 202500.0, 7497500.0]])
    return {
        "vector_buffer": {"INPUT_VECTOR": points, "DISTANCE": 300, "DISSOLVE": True},
        "vector_centroid": {"INPUT_VECTOR": areas, "INSIDE": True},
        "vector_boundary": {"INPUT_VECTOR": areas},
        "vector_envelope": {"INPUT_VECTOR": lines},
        "vector_hull": {"INPUT_VECTOR": points, "BY": "kind"},
        "vector_dissolve": {"INPUT_VECTOR": areas, "BY": "kind"},
        "vector_explode": {"INPUT_VECTOR": lambda done: done["vector_dissolve"]["OUTPUT_VECTOR"]},
        "vector_make_valid": {"INPUT_VECTOR": t.layer("Polygon", [(_bowtie(t), [])])},
        "vector_geometry": {"INPUT_VECTOR": areas},
        "vector_shape": {"INPUT_VECTOR": areas, "GEOMETRY": "inscribed"},
        "vector_simplify": {"INPUT_VECTOR": lines, "TOLERANCE": 2000},
        "vector_smooth": {"INPUT_VECTOR": lines, "ITERATIONS": 2},
        "vector_coverage_node": {"INPUT_VECTOR": uneven},
        "vector_coverage_simplify": {"INPUT_VECTOR": lambda done: done["vector_coverage_node"]["OUTPUT_VECTOR"],
                                     "TOLERANCE": 200},
        "vector_coverage_validate": {"INPUT_VECTOR": t.layer("Polygon", [(t.box(5, 5, 25, 25), []),
                                                                         (t.box(20, 5, 45, 25), [])])},
        "vector_delaunay": {"INPUT_VECTOR": points},
        "vector_voronoi": {"INPUT_VECTOR": points, "INPUT_CLIP": t.layer("Polygon", [(t.box(5, 5, 45, 45), [])])},
        "vector_points": {"INPUT_VECTOR": areas, "METHOD": "regular", "SPACING": 500},
        "vector_points_along": {"INPUT_VECTOR": lines, "SPACING": 500},
        "vector_split_lines": {"INPUT_VECTOR": lines, "LENGTH": 1000},
        "vector_substring": {"INPUT_VECTOR": lines, "START": 0.25, "END": 0.75, "NORMALIZED": True},
        "vector_clip": {"INPUT_VECTOR": areas, "INPUT_MASK": mask},
        "vector_overlay": {"INPUT_VECTOR": areas, "INPUT_OTHER": mask, "HOW": "union"},
        "vector_split": {"INPUT_VECTOR": areas, "INPUT_LINES": lines},
        "vector_select_by_location": {"INPUT_VECTOR": points, "INPUT_OTHER": mask},
        "vector_spatial_join": {"INPUT_VECTOR": areas, "INPUT_OTHER": points, "MODE": "summary", "FIELDS": "weight"},
        "vector_nearest": {"INPUT_VECTOR": points, "INPUT_OTHER": lines, "K": 2},
        "vector_shortest_line": {"INPUT_VECTOR": points, "INPUT_OTHER": lines},
        "vector_closest_point": {"INPUT_VECTOR": points, "INPUT_OTHER": lines, "MAX_DISTANCE": 1000},
        "vector_locate": {"INPUT_VECTOR": points, "INPUT_LINES": lines},
        "vector_calc": {"INPUT_VECTOR": areas, "EXPRESSION": "geometry.area / 10000", "COLUMN": "hectares"},
        "vector_filter": {"INPUT_VECTOR": areas, "EXPRESSION": "weight > 1 and kind == \"x\""},
        "vector_cluster": {"INPUT_VECTOR": points, "DISTANCE": 800, "MIN_POINTS": 2},
        "vector_join": {"INPUT_VECTOR": areas, "INPUT_TABLE": table, "KEY": "number"},
        "vector_from_table": {"INPUT_TABLE": table, "CRS": "EPSG:31983"},
        "vector_reproject": {"INPUT_VECTOR": areas, "CRS": "EPSG:4326"},
        "vector_polygonize": {"INPUT_MAP": classes},
        "vector_rasterize": {"INPUT_VECTOR": areas, "INPUT_LIKE": values, "FIELD": "weight"},
        "vector_distance": {"INPUT_VECTOR": lines, "INPUT_LIKE": values},
        "vector_density": {"INPUT_VECTOR": points, "INPUT_MAP": values, "RADIUS": 800, "UNITS": "hectares"},
        "vector_zonal": {"INPUT_VECTOR": areas, "INPUT_MAP": values},
        "vector_exact_sum": {"INPUT_VECTOR": areas, "INPUT_MAP": values},
        "vector_extract": {"INPUT_VECTOR": points, "INPUT_MAP": values, "METHOD": "bilinear"},
        "vector_grid_zones": {"INPUT_MAP": values, "SIZE": N * 100 / 3},
    }


def _bowtie(t):
    """A polygon whose ring crosses itself."""
    from qgis.core import QgsGeometry

    a, b, d, e = (t.point(*p).asPoint() for p in ((10, 10), (30, 30), (30, 10), (10, 30)))
    return QgsGeometry.fromWkt(f"POLYGON (({', '.join(f'{p.x()} {p.y()}' for p in (a, b, d, e, a))}))")
