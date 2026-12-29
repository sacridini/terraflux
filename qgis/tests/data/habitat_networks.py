"""The data of the tools of qgis/tools/habitat_networks.toml: a map and polygons of habitat patches, the tables of a small network
and projects of Circuitscape, Omniscape and Conefor. Read by run.py."""

import numpy as np

N = 40
r, c = np.mgrid[:N, :N]


def build(t):
    # five patches in a line and one apart, the second map with one lost and another shrunk
    def patches(boxes):
        a = np.full((N, N), 2.0)
        for i, j, h, w in boxes:
            a[i : i + h, j : j + w] = 1
        return a

    spots = [(4, 2, 7, 7), (5, 13, 4, 4), (4, 22, 8, 8), (18, 24, 4, 4), (28, 22, 8, 9), (28, 3, 6, 6)]
    before = t.raster("habitat_2000", patches(spots), "byte")
    after = t.raster("habitat_2010", patches([spots[0], spots[2], spots[3], (28, 22, 6, 6), spots[5]]), "byte")
    resistance = t.raster("resistance", np.where(patches(spots) == 1, 2.0, 20.0 + 10 * (c > 18)))
    polygons = t.layer("Polygon", [(t.box(j, i, j + w, i + h), [k + 1]) for k, (i, j, h, w) in enumerate(spots)],
                       "&field=pid:integer")
    region = t.layer("Polygon", [(t.box(0, 0, N, N), [])])
    nodes = t.table("nodes", ["id", "attribute", "old"], [[1, 50, 1], [2, 20, 1], [3, 80, 1], [4, 30, 0]])
    pairs = t.table("pairs", ["from", "to", "value"],
                    [[1, 2, 400.0], [2, 3, 600.0], [1, 3, 1500.0], [3, 4, 300.0], [2, 4, 900.0], [1, 4, 2000.0]])
    changes = t.table("changes", ["from", "to", "value"], [[1, 2, 5000.0], [1, 6, 300.0]])
    occupants = t.layer("Point", [(t.point(j + w // 2, i + h // 2), [h * w / 100.0 * 100, int(k % 2 == 0)])
                                  for k, (i, j, h, w) in enumerate(spots)], "&field=area:double&field=occupied:integer")

    folder = t.folder
    (folder / "nodes.txt").write_text("1 50\n2 20\n3 80\n4 30\n", encoding="utf-8")
    (folder / "distances.txt").write_text("1 2 400\n2 3 600\n1 3 1500\n3 4 300\n2 4 900\n1 4 2000\n",
                                          encoding="utf-8")
    t.raster("cs_resistance", np.where(c > 18, 10.0, 1.0) + (r > 30))
    points = np.zeros((N, N))
    points[5, 4], points[20, 35], points[35, 8] = 1, 2, 3
    t.raster("cs_points", points, "byte")
    source, ground = np.zeros((N, N)), np.zeros((N, N))
    source[5, 4], ground[35, 35] = 1, 1
    t.raster("cs_source", source)
    t.raster("cs_ground", ground)

    def ini(name, lines):
        path = folder / f"{name}.ini"
        # (full paths: with names relative to the .ini, the operator finds no raster on Windows)
        here = folder.as_posix()
        lines = [line.replace("= cs_", f"= {here}/cs_").replace("= reclass", f"= {here}/reclass")
                 .replace("= omniscape_out", f"= {here}/omniscape_out").replace("output_file = ", f"output_file = {here}/") for line in lines]
        path.write_text("\n".join(lines) + "\n", encoding="utf-8")
        return str(path)

    habitat = ["habitat_file = cs_resistance.tif", "habitat_map_is_resistances = True"]
    pairwise = ini("pairwise", ["scenario = pairwise", "point_file = cs_points.tif", *habitat,
                                "write_cur_maps = True", "write_volt_maps = True", "write_max_cur_maps = True",
                                "output_file = pairwise.out"])
    advanced = ini("advanced", ["scenario = advanced", "source_file = cs_source.tif", "ground_file = cs_ground.tif",
                                "ground_file_is_resistances = True", *habitat, "write_cur_maps = True",
                                "write_volt_maps = True", "output_file = advanced.out"])
    omni = ini("omniscape", ["resistance_file = cs_resistance.tif", "radius = 6", "block_size = 3",
                             "source_from_resistance = true", "r_cutoff = 5", "calc_flow_potential = true",
                             "calc_normalized_current = true", "reclassify_resistance = true",
                             "reclass_table = reclass.txt", "write_raw_currmap = true",
                             "project_name = omniscape_out"])
    (folder / "reclass.txt").write_text("1 1\n2 2\n10 8\n11 9\n", encoding="utf-8")

    edges = t.table("edges", ["a", "b", "resistance"],
                    [[1, 2, 1.0], [2, 3, 2.0], [3, 4, 1.0], [1, 3, 4.0], [2, 4, 3.0]])
    sources = t.table("sources", ["node", "current"], [[1, 1.0]])
    grounds = t.table("grounds", ["node", "resistance"], [[4, 0.0]])

    graph = {"INPUT_MAP": before, "HABITAT": "1", "DISPERSAL": 800, "AREA_UNIT": "ha"}
    polys = {"INPUT_PATCHES": polygons, "ID": "pid", "DISPERSAL": 800, "AREA_UNIT": "ha"}
    return {
        "habitat_centrality": {**graph, "COLUMN": "BWC"},
        "habitat_centrality_polygons": polys,
        "habitat_link_importance": graph,
        "habitat_link_change": {**graph, "INPUT_CHANGES": changes},
        "habitat_eca_change": {"INPUT_MAPS": [before, after], "HABITAT": "1", "LANDSCAPE_AREA": 1600, "DISPERSAL": 800,
                               "AREA_UNIT": "ha"},
        "habitat_eca_change_grid": {"INPUT_MAPS": [before, after], "INPUT_HABITAT": 1, "INPUT_REGION": region,
                                    "CELL_AREA": 4000000, "DISTANCE": 800},
        "habitat_network_tables": {"INPUT_NODES": nodes, "INPUT_PAIRS": pairs, "DISPERSAL": 600,
                                   "RESTORATION": "old"},
        "conefor_read": {"NODES": str(folder / "nodes.txt"), "CONNECTIONS": str(folder / "distances.txt"),
                         "DISPERSAL": 600},
        "conefor_write": {"INPUT_MAP": before, "HABITAT": "1", "AREA_UNIT": "ha",
                          "NODES": str(folder / "out_nodes.txt"), "CONNECTIONS": str(folder / "out_distances.txt")},
        "conefor_write_polygons": {"INPUT_PATCHES": polygons, "ID": "pid", "AREA_UNIT": "ha",
                                   "NODES": str(folder / "poly_nodes.txt"),
                                   "CONNECTIONS": str(folder / "poly_distances.txt")},
        "habitat_network_walks": {"INPUT_PATCHES": polygons, "ID": "pid", "INPUT_RESISTANCE": resistance,
                                  "DISPERSAL_DISTANCE": 1500, "AREA_UNIT": "ha", "MIN_LINK": 0.001},
        "conn_settlement_probabilities": {"INPUT_VECTOR": polygons, "ID": "pid", "INPUT_RESISTANCE": resistance,
                                          "DISPERSAL_DISTANCE": 1500},
        "conn_distances": {"INPUT_MAP": before, "HABITAT": "1", "DISTANCE": "edge"},
        "conn_focal_nodes": {"INPUT_VECTOR": polygons, "ID": "pid", "DISTANCE": "800", "SEARCH_BUFFER": "1000"},
        "conn_make_grid": {"INPUT_REGION": region, "CELL_AREA": 1000000},
        "conn_protconn_raster": {"INPUT_PROTECTED": before_ids(t, patches(spots)), "INPUT_REGION": region,
                                 "DISTANCE": "800, 3000"},
        "conn_metapopulation": {"INPUT_PATCHES": occupants, "ALPHA": 0.002, "X": 0.5, "Y": 1, "E": 0.04,
                                "AREA": "area", "OCCUPIED": "occupied", "STEPS": 30},
        "circuitscape_project_pairwise": {"PATH": pairwise},
        "circuitscape_project_advanced": {"PATH": advanced},
        "circuit_omniscape_ini": {"PATH": omni},
        "circuit_network_pairwise": {"INPUT_GRAPH": edges, "FOCAL_NODES": "1, 4"},
        "circuit_network_advanced": {"INPUT_GRAPH": edges, "INPUT_SOURCES": sources, "INPUT_GROUNDS": grounds},
    }


def before_ids(t, habitat):
    """The patches of a habitat map, each with its number (protected areas by their ids)."""
    ids, last = np.zeros_like(habitat), 0
    for i in range(N):
        for j in range(N):
            if habitat[i, j] == 1 and ids[i, j] == 0:
                last += 1
                stack = [(i, j)]
                while stack:
                    a, b = stack.pop()
                    if 0 <= a < N and 0 <= b < N and habitat[a, b] == 1 and ids[a, b] == 0:
                        ids[a, b] = last
                        stack += [(a + 1, b), (a - 1, b), (a, b + 1), (a, b - 1)]
    return t.raster("protected_ids", np.where(ids > 0, ids, np.nan))
