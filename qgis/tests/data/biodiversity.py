# SPDX-License-Identifier: GPL-3.0-or-later
"""The data of the biodiversity tools: four species, each in a part of a square."""

import numpy as np
from every_tool import N, c, r

SPECIES = {"sp_a": (30, 30, 26), "sp_b": (15, 15, 12), "sp_c": (45, 15, 12), "sp_d": (40, 45, 14)}


def build(t):
    rng = np.random.default_rng(4)
    found = [(n, *np.clip(rng.normal((x, y), s / 2), 0, N - 1).astype(int)) for n, (x, y, s) in SPECIES.items() for _ in range(40)]
    records = t.layer("Point", [(t.point(int(x), int(y)), [n, 1 + k % 3]) for k, (n, x, y) in enumerate(found)],
                      "&field=species:string&field=seen:integer")
    maps = [t.raster(n, np.hypot(c - x, r - y) < s, "byte") for n, (x, y, s) in SPECIES.items()]
    tree = t.file("tree.nwk", "((sp_a:1,sp_b:1):1,(sp_c:1.5,sp_d:1.5):0.5);")
    matrix = t.file("matrix.csv", "x,y,sp_a,sp_b,sp_c,sp_d\n" + "".join(
        f"{a},,{','.join(str(abs(i - j)) for j in range(4))}\n" for i, a in enumerate(SPECIES)))
    traits = t.file("traits.csv", "species,mass,length\nsp_a,10,3\nsp_b,20,4\nsp_c,40,8\nsp_d,5,2\n")
    table = t.file("records.csv", "species,x,y,count\n" + "".join(f"{n},{x * 100},{y * 100},1\n" for n, x, y in found))
    gbif = t.file("gbif.csv", "species\tdecimalLongitude\tdecimalLatitude\tbasisOfRecord\toccurrenceStatus\n" + "".join(
        f"{n}\t{-45 + x / 50}\t{-22 + y / 50}\tHUMAN_OBSERVATION\tPRESENT\n" for n, x, y in found))
    side = {"INPUT_FEATURES": records, "LABEL": "species", "CELL_SIZES": "1000, 1000"}
    return {
        "biodiversity_indices": {**side, "TREE": tree, "CALCULATIONS": "richness, endemism_whole, pd, pe, pd_node_list",
                                 "CONDITIONS": "sp_self_only()\nsp_circle (radius => 1500)"},
        "biodiversity_indices_occurrences": {"PATH": gbif, "CELL_SIZES": "0.2, 0.2"},
        "biodiversity_indices_table": {"PATH": table, "CELL_SIZES": "1000, 1000", "COUNT_COLUMNS": "count",
                                       "CRS": "EPSG:31983"},
        "biodiversity_indices_hexagons": {"INPUT_RECORDS": records, "LABEL": "species", "SIZE": 800, "COUNT": "seen"},
        "biodiversity_indices_h3": {"INPUT_RECORDS": records, "LABEL": "species", "RESOLUTION": 7},
        "biodiversity_traits": {**side, "TRAITS": traits, "PROPERTY_COLUMNS": "mass, length"},
        "biodiversity_clusters": {**side, "MATRIX": matrix, "CALCULATIONS": "richness", "K": 3},
        "biodiversity_region_grower": {"INPUT_MAPS": maps, "CELL_SIZES": "1000, 1000", "TREE": tree, "CALCULATIONS": "pd", "K": 3},
        "biodiversity_randomisation": {**side, "TREE": tree, "CALCULATIONS": "richness, pe, phylo_rpe2",
                                       "ITERATIONS": 19},
    }
