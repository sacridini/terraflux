#!/usr/bin/env python3
"""The translations of the QGIS plugin (qgis/provider/terraflux_processing/words/<language>.json): every text of the
catalogue and of the plugin's own code, English to translation.

    python tools/qgis_words.py                       how many texts each language lacks
    python tools/qgis_words.py --check               the same, an error when any lacks
    python tools/qgis_words.py --missing pt a.json   the texts pt lacks, a JSON list to translate
    python tools/qgis_words.py --add pt a.json b.json   the list and its translations, in the same order, put in the file
"""

import argparse
import ast
import json
import re
import sys
from pathlib import Path

PACKAGE = Path(__file__).resolve().parents[1] / "qgis" / "provider" / "terraflux_processing"
LANGUAGES = ("pt", "es")


def texts() -> list[str]:
    """Every text to translate, once, in the order it is met."""
    found = {}
    for tool in json.loads((PACKAGE / "catalog.json").read_text(encoding="utf-8"))["tools"]:
        for key in ("title", "group", "help"):
            found[tool[key]] = None
        for part in ("inputs", "params", "outputs"):
            for e in tool[part]:
                found[e["label"]] = found[e["doc"]] = None
    for file in sorted(PACKAGE.glob("*.py")):
        for node in ast.walk(ast.parse(file.read_text(encoding="utf-8"))):
            if isinstance(node, ast.Call) and getattr(node.func, "id", "") == "tr" and node.args:
                if not isinstance(node.args[0], ast.Constant):
                    raise SystemExit(f"{file.name}:{node.lineno}: tr() of a text that is not written there")
                found[node.args[0].value] = None
    return [t for t in found if t.strip()]


def places(text: str) -> list[str]:
    return sorted(re.findall(r"\{\w*\}|</?\w+>", text))


def read(language: str) -> dict:
    file = PACKAGE / "words" / f"{language}.json"
    return json.loads(file.read_text(encoding="utf-8")) if file.is_file() else {}


def main() -> int:
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("--check", action="store_true")
    a.add_argument("--missing", nargs=2, metavar=("LANGUAGE", "FILE"))
    a.add_argument("--add", nargs=3, metavar=("LANGUAGE", "TEXTS", "TRANSLATIONS"))
    a = a.parse_args()
    known = texts()
    if a.missing:
        have = read(a.missing[0])
        lacking = [t for t in known if t not in have]
        Path(a.missing[1]).write_text(json.dumps(lacking, ensure_ascii=False, indent=0) + "\n", encoding="utf-8")
        print(f"{len(lacking)} texts")
        return 0
    if a.add:
        language, *files = a.add
        source, translated = (json.loads(Path(f).read_text(encoding="utf-8")) for f in files)
        if len(source) != len(translated):
            raise SystemExit(f"{len(source)} texts and {len(translated)} translations")
        wrong = [t for t, w in zip(source, translated) if not w.strip() or places(t) != places(w)]
        if wrong:
            raise SystemExit("empty, or not with the same {places} and <tags>:\n" + "\n".join(wrong))
        have = {**read(language), **dict(zip(source, translated))}
        # (in the order of the catalogue, without those no longer used)
        kept = {t: have[t] for t in known if t in have}
        (PACKAGE / "words").mkdir(exist_ok=True)
        (PACKAGE / "words" / f"{language}.json").write_text(
            json.dumps(kept, ensure_ascii=False, indent=0) + "\n", encoding="utf-8", newline="\n")
    lacks = {lang: sum(t not in have for t in known) for lang in LANGUAGES for have in [read(lang)]}
    print(f"{len(known)} texts; lacking: " + ", ".join(f"{k} {v}" for k, v in lacks.items()))
    return 1 if a.check and any(lacks.values()) else 0


if __name__ == "__main__":
    sys.exit(main())
