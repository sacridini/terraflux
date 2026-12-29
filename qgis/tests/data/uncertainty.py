# SPDX-License-Identifier: GPL-3.0-or-later
"""The data of the tools of uncertainty, sensitivity, checks, plugins and values."""

import numpy as np
from every_tool import c, r, smooth

# (a function of two values: their sum)
ADD = """(module
  (func (export "cell") (param f64 f64) (result f64)
    local.get 0
    local.get 1
    f64.add))
"""


def build(t):
    value = t.raster("value", 100.0 + 10 * smooth(1))
    sd = t.raster("sd", 1 + np.abs(smooth(2)))
    factor = t.raster("factor", 0.47 + 0.01 * smooth(3))
    factor_sd = t.raster("factor_sd", np.full(r.shape, 0.02))
    forest = [smooth(1) + 0.5 * smooth(2) > cut for cut in (-0.5, -0.1, 0.3)]
    land = [np.where(f, 1, np.where(smooth(3) > 0.9, 3, 2)) for f in forest]
    lulc = [t.raster(f"land_{y}", v, "byte") for y, v in zip((2000, 2010, 2020), land)]
    core = t.raster("core", np.where((r < 20) & (c < 20), 1, np.nan))
    module = t.folder / "add.wat"
    module.write_text(ADD, encoding="utf-8")
    # Morris: four trajectories of three factors on four levels, one factor moved by 2/3 at each run
    rng, runs = np.random.default_rng(4), []
    for _ in range(4):
        x = rng.integers(0, 2, 3) / 3
        runs.append(x.copy())
        for k in rng.permutation(3):
            x[k] += 2 / 3
            runs.append(x.copy())
    design = t.table("design", ["run", "a", "b", "c"], [[k + 1, *map(float, x)] for k, x in enumerate(runs)])
    results = t.table("results", ["y"], [[float(5 * x[0] + x[1] ** 2 + 0.1 * x[2])] for x in runs])
    # Saltelli's runs of two factors: A, AB_a, AB_b, BA_a, BA_b, B for each of 16 base points
    draws = []
    for a, b in zip(rng.random((16, 2)), rng.random((16, 2))):
        draws += [a, [b[0], a[1]], [a[0], b[1]], [a[0], b[1]], [b[0], a[1]], b]
    saltelli = t.table("saltelli", ["run", "a", "b"], [[k + 1, *map(float, x)] for k, x in enumerate(draws)])
    answers = t.table("answers", ["y"], [[float(3 * x[0] + x[0] * x[1])] for x in draws])
    product = {"INPUT_X": value, "INPUT_SD_X": sd, "INPUT_V": factor, "INPUT_SD_V": factor_sd}
    areas = t.table("areas", ["share", "area"], [[0.25, 1200.0], [0.75, 3600.0]])
    unsure = t.table("unsure", ["name", "value", "sd"], [["share", 0.47, 0.02], ["base", 5, 1]])
    ranges = t.table("ranges", ["name", "low", "high"], [["growth", 0, 2], ["decay", 0.1, 0.5]])
    of_value = {"INPUT_MAPS": [value], "EXPRESSION": "value * share + base", "PARAMETERS": unsure}
    return {
        "uncertainty_delta": of_value,
        "uncertainty_monte_carlo": {**of_value, "N": 50, "SEED": 3},
        "sensitivity_design": {"METHOD": "morris", "FACTORS": ranges, "N": 6},
        "uncertainty_interval": {"INPUT_VALUE": value, "INPUT_SD": sd},
        "uncertainty_product_sd": product, "uncertainty_product_sd_total": product,
        "uncertainty_sum_sd": {"INPUT_SD": sd, "INPUT_WEIGHTS": factor},
        "sensitivity_morris": {"INPUT_DESIGN": design, "INPUT_RESULTS": results},
        "sensitivity_sobol": {"INPUT_DESIGN": saltelli, "INPUT_RESULTS": answers, "SECOND_ORDER": True},
        "check_accuracy": {"INPUT_MAP": lulc[1], "INPUT_REFERENCE": lulc[0], "MIN": 0.5},
        "check_area_kept": {"INPUT_BEFORE": lulc[1], "INPUT_AFTER": lulc[1], "INPUT_WITHIN": core, "CLASS": 1},
        "check_demand": {"INPUT_MAPS": lulc, "INPUT_LANDSCAPE": lulc[1], "INPUT_STEP": 10,
                         "TIMES": "2000, 2010, 2020"},
        "check_no_nodata": {"INPUT_MAP": lulc[1], "INPUT_WITHIN": core},
        "check_range": {"INPUT_VALUE": value, "MIN": 0, "MAX": 200},
        "check_assert": {"INPUT_A": lulc[1], "INPUT_N": 3, "EXPRESSION": "a >= 1 and a <= n"},
        "plugin_wasm": {"INPUT_A": value, "INPUT_B": sd, "PATH": str(module)},
        "value_calc": {"INPUT_A": 12000, "INPUT_T": areas, "EXPRESSION": "a / 10000 + t.share", "ROW": 2},
        "value_text": {"INPUT_A": 2020, "TEXT": "out/map_{a}_{value}.tif", "EXPRESSION": "a - 2000"},
    }
