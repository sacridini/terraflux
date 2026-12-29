# SPDX-License-Identifier: GPL-3.0-or-later
"""The texts in QGIS's language: words/<language>.json, English text to its translation. A text without one stays in
English. tools/qgis_words.py keeps the files."""

import json
import os
from pathlib import Path

from qgis.core import QgsApplication

FOLDER = Path(__file__).parent / "words"
_read = {}


def language():
    """"pt", "es"...: QGIS's, or the one asked for by TERRAFLUX_QGIS_LANGUAGE (the tests)."""
    return (os.environ.get("TERRAFLUX_QGIS_LANGUAGE") or QgsApplication.locale())[:2].lower()


def _words():
    its = language()
    if its not in _read:
        file = FOLDER / f"{its}.json"
        _read[its] = json.loads(file.read_text(encoding="utf-8")) if file.is_file() else {}
    return _read[its]


def tr(text, **values):
    """A text (written whole where it is used, for the tool to find it), its {places} filled."""
    text = _words().get(text) or text
    return text.format(**values) if values else text


def of_tools(tools):
    """The catalogue in QGIS's language; the English title stays among the words a tool is found by."""
    words = _words()
    if not words:
        return tools

    def told(entry, *keys):
        return {**entry, **{k: words.get(entry[k]) or entry[k] for k in keys}}

    return [{**told(t, "title", "group", "help"), "tags": [*t["tags"], t["title"]],
             **{part: [told(e, "label", "doc") for e in t[part]] for part in ("inputs", "params", "outputs")}}
            for t in tools]
