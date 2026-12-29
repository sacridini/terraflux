# SPDX-License-Identifier: GPL-3.0-or-later
"""Terraflux's tools for QGIS's Processing. It comes with Terraflux; the plugin `terraflux` loads it."""


def provider(program: str):
    """The Processing provider, its tools run by the terraflux at `program`."""
    from .provider import TerrafluxProvider

    return TerrafluxProvider(program)
