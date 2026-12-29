# SPDX-License-Identifier: GPL-3.0-or-later
"""The loader's few texts in QGIS's language (those of the tools come with them)."""

import os

from qgis.core import QgsApplication

WORDS = {
    "pt": {
        "Check and repair...": "Verificar e reparar...",
        "Download": "Baixar",
        "Repair": "Reparar",
        "Terraflux is not installed on this computer: its tools need it.":
            "O Terraflux não está instalado neste computador: as ferramentas precisam dele.",
        "{program} has no QGIS tools: update Terraflux.":
            "{program} não tem as ferramentas do QGIS: atualize o Terraflux.",
        "The tools of {program} were not loaded: {why}": "As ferramentas de {program} não foram carregadas: {why}",
        "{program} did not check itself: {why} Update Terraflux.":
            "{program} não se verificou: {why} Atualize o Terraflux.",
        "Processing toolbox": "Caixa de ferramentas de processamento",
        "{n} Terraflux tools are loaded.": "{n} ferramentas do Terraflux estão carregadas.",
        "Terraflux's tools were not loaded.": "As ferramentas do Terraflux não foram carregadas.",
        "Something is left to put right.": "Ainda há algo a corrigir.",
        "All is well with Terraflux in QGIS.": "Tudo certo com o Terraflux no QGIS.",
    },
    "es": {
        "Check and repair...": "Verificar y reparar...",
        "Download": "Descargar",
        "Repair": "Reparar",
        "Terraflux is not installed on this computer: its tools need it.":
            "Terraflux no está instalado en este equipo: las herramientas lo necesitan.",
        "{program} has no QGIS tools: update Terraflux.":
            "{program} no tiene las herramientas de QGIS: actualice Terraflux.",
        "The tools of {program} were not loaded: {why}": "Las herramientas de {program} no se cargaron: {why}",
        "{program} did not check itself: {why} Update Terraflux.":
            "{program} no se verificó: {why} Actualice Terraflux.",
        "Processing toolbox": "Caja de herramientas de procesos",
        "{n} Terraflux tools are loaded.": "{n} herramientas de Terraflux están cargadas.",
        "Terraflux's tools were not loaded.": "Las herramientas de Terraflux no se cargaron.",
        "Something is left to put right.": "Todavía hay algo por corregir.",
        "All is well with Terraflux in QGIS.": "Todo está bien con Terraflux en QGIS.",
    },
}


def language():
    """"pt", "es"...: QGIS's, or the one asked for by TERRAFLUX_QGIS_LANGUAGE (the tests)."""
    return (os.environ.get("TERRAFLUX_QGIS_LANGUAGE") or QgsApplication.locale())[:2].lower()


def tr(text, **values):
    text = WORDS.get(language(), {}).get(text, text)
    return text.format(**values) if values else text
