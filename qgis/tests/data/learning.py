# SPDX-License-Identifier: GPL-3.0-or-later
"""The data of the machine learning tools."""

from every_tool import smooth


def build(t):
    a, b = t.raster("a", smooth(1)), t.raster("b", smooth(2))
    cover = t.raster("cover", 1 + (smooth(1) > 0) + (smooth(2) > 0.5), "byte")
    return {
        "ml_fit_maps": {"INPUT_PREDICTORS": [a, b], "INPUT_TARGET": cover, "SAMPLE": "500", "CV": 3, "N_ESTIMATORS": 20},
        "ml_predict_maps": {"INPUT_MODEL": lambda done: done["ml_fit_maps"]["OUTPUT_MODEL"], "INPUT_PREDICTORS": [a, b]},
    }
