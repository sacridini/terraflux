# SPDX-License-Identifier: GPL-3.0-or-later
"""Terraflux in QGIS: a thin loader of the tools that come with the Terraflux installed on this computer."""


def classFactory(iface):
    from .plugin import TerrafluxPlugin

    return TerrafluxPlugin(iface)
