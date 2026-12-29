# SPDX-License-Identifier: GPL-3.0-or-later
"""The data of the tools of image objects."""

import numpy as np
from every_tool import N, c, r, smooth


def build(t):
    # three covers: water (north-west), field (north-east), forest (south), each with a tone of its own
    cover = np.where(r >= 30, 2, np.where(c < 30, 0, 1))
    image = t.raster("image", np.array([10.0, 50.0, 90.0])[cover] + 4 * smooth(1))
    after = t.raster("after", np.array([10.0, 50.0, 90.0])[cover] + 4 * smooth(2))
    objects = t.raster("objects", (r // 7) * 10 + c // 7 + 1)
    names = ["water", "field", "forest"]
    dots = [(x, y) for x in range(3, N, 6) for y in range(3, N, 6)]
    samples = t.layer("Point", [(t.point(x, y), [names[int(cover[y, x])]]) for x, y in dots], "&field=cover:string")
    # (scattered at random, for the folds by place)
    scattered = t.layer("Point", [(t.point(int(x), int(y)), [names[int(cover[y, x])]])
                                  for x, y in np.random.default_rng(3).integers(0, N, (60, 2))], "&field=cover:string")
    # the reference of the accuracy: most right, a few wrong
    truth = t.layer("Point", [(t.point(x + 1, y + 1), [names[(int(cover[y + 1, x + 1]) + (k % 11 == 0)) % 3]])
                              for k, (x, y) in enumerate(dots)], "&field=cover:string")
    # a classification as polygons: each cover in squares of 10 cells
    classified = t.layer("Polygon", [(t.box(x, y, x + 10, y + 10), [names[int(cover[y, x])]])
                                     for y in range(0, N, 10) for x in range(0, N, 10)], "&field=class:string")
    parcels = t.layer("Polygon", [(t.box(0, 0, 22, 60), ["a"]), (t.box(22, 0, 60, 40), ["b"]),
                                  (t.box(22, 40, 60, 60), ["c"])], "&field=name:string")
    reference = t.layer("Polygon", [(t.box(0, 0, 30, 30), []), (t.box(30, 0, 60, 30), []), (t.box(0, 30, 60, 60), [])])
    markers = t.raster("markers", np.where((r % 20 == 10) & (c % 20 == 10), (r // 20) * 3 + c // 20 + 1, np.nan))
    height = t.raster("height", np.cos((r - 3) * np.pi / 7) * np.cos((c - 3) * np.pi / 7) + 0.05 * smooth(3))
    dates = [f"2024-{m:02}-01" for m in range(1, 13)]
    series = [t.raster(f"ndvi_{d}", 0.4 + 0.3 * np.sin((m - 3) * np.pi / 6) * (cover > 0) + 0.02 * smooth(10 + m))
              for m, d in enumerate(dates, 1)]
    extra = t.table("scores", ["id", "score"], [[k, k % 7 + 0.5] for k in range(1, 82)])
    both = t.table("both", ["before", "after"], [["water", "water"]] * 8 + [["field", "field"]] * 6
                   + [["field", "forest"]] * 2 + [["forest", "forest"]] * 9 + [["forest", "field"]] * 3)
    matrix = t.table("matrix", ["class", "field", "forest", "water"],
                     [["field", 1.0, 0.5, 0.0], ["forest", 0.3, 1.0, 0.0], ["water", 0.0, 0.0, 1.0]])
    hypotheses = [t.raster(name, np.clip(1 - np.abs(image_values - centre) / 60, 0, 1))
                  for name, centre, image_values in ((n, k, np.array([10.0, 50.0, 90.0])[cover] + 4 * smooth(1))
                                                     for n, k in zip(names, (10, 50, 90)))]
    of_image = {"INPUT_IMAGE": image}
    on_objects = {"INPUT_MAP": objects, "INPUT_IMAGE": image}
    on_classes = {"INPUT_CLASSIFIED": classified, "INPUT_IMAGE": image}
    wrong_tone = t.layer("LineString", [(t.line((10, 3), (17, 3)), []), (t.line((31, 45), (38, 45), (45, 45)), [])])
    return {
        "objects_edit": {**on_objects, "JOINED": wrong_tone,
                         "CUT": t.layer("LineString", [(t.line((20, 24), (29, 24)), [])]),
                         "DELETED": t.layer("Point", [(t.point(3, 3), [])]),
                         "ABSORBED": t.layer("Point", [(t.point(52, 52), [])])},
        "objects_rules": {**on_objects, "CLASSES": t.table(
            "rules", ["name", "rule", "parent", "colour"],
            [["wet", "below(mean_image, 20, 40)", "", "#3366cc"], ["dry", "above(mean_image, 20, 40)", "", "#cc9933"],
             ["field", "mean_image < 70", "dry", "#eecc33"], ["forest", "mean_image >= 70", "dry", "#117733"]])},
        "objects_reclassify": {**on_classes, "CLASSES": "water: other, field: other", "MERGE": True},
        "segment_slic": {**of_image, "SIZE": 8, "INPUT_BOUNDS": parcels},
        "segment_snic": {**of_image, "SIZE": 8},
        "segment_felzenszwalb": {**of_image, "K": 2, "MIN_SIZE": 20},
        "segment_meanshift": {**of_image, "SPATIAL_RADIUS": 3},
        "segment_quickshift": {**of_image, "KERNEL_SIZE": 2, "MAX_DIST": 8},
        "segment_region_growing": {**of_image, "THRESHOLD": 0.05, "MINSIZE": 10},
        "segment_watershed": {**of_image, "INPUT_MARKERS": markers},
        "segment_quadtree": {**of_image, "THRESHOLD": 12, "MIN_SIZE": 2},
        "segment_chessboard": {**of_image, "SIZE": 9},
        "segment_threshold": {**of_image, "CLASSES": 3},
        "segment_optimize": {**of_image, "VALUES": "10, 20, 40", "INPUT_REFERENCE": reference, "OBJECTIVE": "f_overlap"},
        "merge_by_spectral_difference": {**on_objects, "MAX_DIFFERENCE": 8},
        "objects_from_polygons": {"INPUT_VECTOR": parcels, "INPUT_LIKE": image},
        "segmentation_scales": {**of_image, "LEVELS": 12},
        "evaluate_segmentation": {"INPUT_MAP": objects, "INPUT_REFERENCE": reference},
        "objects_remove_small": {"INPUT_MAP": objects, "INPUT_IMAGE": image, "MIN_CELLS": 20},
        "objects_calc": {**on_objects, "EXPRESSION": "nb.mean(mean_image)", "COLUMN": "around"},
        "objects_extrema": {**on_objects, "ATTRIBUTE": "mean_image"},
        "objects_similar": {**on_objects, "EXAMPLES": "1, 2", "TOP": 10},
        "objects_join": {**on_objects, "INPUT_TABLE": extra},
        "objects_fuse": {**on_objects, "FITTING": "sd_image", "GOAL": "min", "THRESHOLD": 2,
                         "IMPROVE": False},
        "objects_resize": {**on_objects, "MODE": "shrink", "STEPS": 1},
        "objects_split": {**on_objects, "BY": "surface", "INPUT_SURFACE": height},
        "merge_similar_objects": {**on_objects, "CONDITION": "abs(a.mean_image - b.mean_image) < 5"},
        "objects_time_series": {**on_objects, "INPUT_SERIES": series, "GROUPS": "phenology, harmonics"},
        "objects_grow": {**on_classes, "CLASS": "water", "CONDITION": "mean_image < 60", "MAX_STEPS": 1},
        "merge_objects_of_a_class": on_classes,
        "objects_sample": {**on_classes, "PER_CLASS": 4},
        "objects_accuracy": {**on_classes, "INPUT_SAMPLES": truth, "CLASS": "cover"},
        "nearest_sample_objects": {**of_image, "INPUT_SAMPLES": samples, "CLASS": "cover", "SCALE": 20},
        "validate_objects_by_place": {**of_image, "INPUT_SAMPLES": scattered, "CLASS": "cover", "SCALE": 10,
                                      "METHOD": "clusters", "K": 3, "TREES": 20},
        "classify_two_dates": {"INPUT_BEFORE": image, "INPUT_AFTER": after, "INPUT_SAMPLES_BEFORE": samples,
                               "INPUT_SAMPLES_AFTER": samples, "CLASS": "cover", "SCALE": 20, "TREES": 20,
                               "INPUT_MATRIX": matrix},
        "transition_possibilities": {"INPUT_SAMPLES": both, "FLOOR": 0.1},
        "resolve_class_hypotheses": {"INPUT_MEMBERSHIPS": hypotheses},
    }
