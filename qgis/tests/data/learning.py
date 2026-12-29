# SPDX-License-Identifier: GPL-3.0-or-later
"""The data of the machine learning tools."""

import numpy as np
from every_tool import smooth


def build(t):
    (t.folder / "after").mkdir()
    a, b = t.raster("a", smooth(1)), t.raster("b", smooth(2))
    cover = t.raster("cover", 1 + (smooth(1) > 0) + (smooth(2) > 0.5), "byte")
    after = [t.raster("a", smooth(1) + (smooth(3) > 1), folder="after"), t.raster("b", smooth(2), folder="after")]
    x = np.random.default_rng(1).normal(size=(120, 3))
    kind = 1 + (x[:, 0] + 0.3 * x[:, 2] > 0) + (x[:, 1] > 0.8)
    rows = t.table("rows", ["ndvi", "slope", "rain", "cover", "fold"],
                   [[*(round(float(v), 4) for v in row), int(k), i % 4 + 1] for i, (row, k) in enumerate(zip(x, kind))])
    maps, table = {"INPUT_PREDICTORS": [a, b]}, {"INPUT_TABLE": rows, "COLUMNS": "ndvi, slope, rain"}
    return {
        "ml_fit_table": {**table, "COLUMN": "cover", "FOLD": "fold", "N_ESTIMATORS": 20, "PREDICTOR": "ndvi"},
        "ml_predict_table": {"INPUT_MODEL": lambda done: done["ml_fit_table"]["OUTPUT_MODEL"], "INPUT_TABLE": rows},
        "ml_kmeans_maps": {**maps, "K": "3"},
        "ml_kmeans_table": {**table, "K": "2, 3, 4"},
        "ml_pca_maps": {**maps, "INPUT_LATER": after, "COMPONENTS": 2},
        "minimum_noise_fraction": {**maps, "COMPONENTS": 1},
        "ml_pca_table": {**table, "COMPONENTS": 2},
        "ml_som_maps": {**maps, "ROWS": 4, "COLS": 5, "CLUSTERS": 3},
        "ml_som_table": {**table, "ROWS": 3, "COLS": 3, "CLUSTERS": 2},
        "ml_fit_maps": {"INPUT_PREDICTORS": [a, b], "INPUT_TARGET": cover, "SAMPLE": "500", "CV": 3, "N_ESTIMATORS": 20},
        "ml_predict_maps": {"INPUT_MODEL": lambda done: done["ml_fit_maps"]["OUTPUT_MODEL"], "INPUT_PREDICTORS": [a, b]},
    }
