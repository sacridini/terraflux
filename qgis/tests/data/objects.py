# SPDX-License-Identifier: GPL-3.0-or-later
"""The data of the tools of image objects."""

from every_tool import c, r, smooth


def build(t):
    image = t.raster("image", smooth(1))
    objects = t.raster("objects", (r // 7) * 10 + c // 7 + 1)
    return {
        "objects_remove_small": {"INPUT_MAP": objects, "INPUT_IMAGE": image, "MIN_CELLS": 20},
    }
