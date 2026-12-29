# SPDX-License-Identifier: GPL-3.0-or-later
"""The data of the tools of tables."""


def build(t):
    patches = t.table("patches", ["id", "class", "area"],
                      [[1, "forest", 12.0], [2, "forest", 30.0], [3, "field", 5.0], [4, "field", 40.0],
                       [5, "town", 8.0]])
    colours = t.table("colours", ["class", "colour"], [["forest", "green"], ["field", "yellow"]])
    changes = t.table("changes", ["from", "to", "cells"], [[1, 1, 50], [1, 2, 10], [2, 2, 40], [2, 1, 3]])
    return {
        "table_aggregate": {"INPUT_TABLE": patches, "BY": "class", "COLUMNS": "area", "STATS": "sum, mean"},
        "table_calc": {"INPUT_TABLE": patches, "COLUMN": "hectares", "EXPRESSION": "area / 10000"},
        "table_filter": {"INPUT_TABLE": patches, "EXPRESSION": "area > 10"},
        "table_join": {"INPUT_LEFT": patches, "INPUT_RIGHT": colours, "ON": "class", "HOW": "inner"},
        "table_pivot": {"INPUT_TABLE": changes, "DIRECTION": "wider", "ID": "from", "NAMES": "to", "VALUES": "cells",
                        "FILL": 0},
        "table_select": {"INPUT_TABLE": patches, "COLUMNS": "area, class"},
        "table_sort": {"INPUT_TABLE": patches, "BY": "area", "DESCENDING": True, "TOP": 3},
    }
