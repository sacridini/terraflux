#!/usr/bin/env python3
"""The translations into Portuguese and Spanish, English text to translation, one JSON file for each language:

- app: the application's interface, the texts inside `t!("...")` and
  `mark!("...")` (crates/app/src, crates/app/words/<language>.json);
- qgis: the QGIS plugin, its catalogue and the texts inside tr("...") (qgis/provider/terraflux_processing/words).

    python tools/words.py                            how many texts each language lacks
    python tools/words.py --check                    the same, an error when any lacks
    python tools/words.py app --missing pt a.json    the texts pt lacks, a JSON list to translate
    python tools/words.py app --add pt a.json b.json the list and its translations, in the same order, put in the file
    python tools/words.py app --left                 the texts of the interface not inside t!() yet, a count by file
    python tools/words.py app --left chat.rs         those of a file, with their lines
"""

import argparse
import ast
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
QGIS = ROOT / "qgis" / "provider" / "terraflux_processing"
APP = ROOT / "crates" / "app"
FOLDERS = {"app": APP / "words", "qgis": QGIS / "words"}
LANGUAGES = ("pt", "es")

STRING = r'"((?:[^"\\]|\\.)*)"'
TOLD = re.compile(r"\b(?:t|mark)!\(\s*" + STRING, re.DOTALL)
# where the interface writes a text as it is (a heuristic: to know what is left, not to check)
PLAIN = re.compile(
    r"(?:\b(?:label|button|small_button|heading|small|strong|weak|menu_button|collapsing|hint_text|on_hover_text"
    r"|on_disabled_hover_text|on_hover_text_at_pointer|section|set_title|add_filter|text)\(|"
    r"\b(?:RichText|Button|Label|Window|CollapsingHeader|Checkbox)::new\(|"
    r"\b(?:checkbox|radio|radio_value|selectable_value|selectable_label)\([^\"\n]{0,80}?)"
    r"\s*(?:egui::)?(?:RichText::new\(\s*)?(?:format!\(\s*)?" + STRING, re.DOTALL)


def unescaped(text: str) -> str:
    """A Rust string as the program has it."""
    text = re.sub(r"\\\r?\n\s*", "", text)
    text = re.sub(r"\\u\{([0-9a-fA-F]+)\}", lambda m: chr(int(m[1], 16)), text)
    return re.sub(r"\\(.)", lambda m: {"n": "\n", "t": "\t"}.get(m[1], m[1]), text)


def app_files() -> list[Path]:
    return sorted((APP / "src").rglob("*.rs"))


def of_app() -> list[str]:
    found = {}
    for file in app_files():
        for m in TOLD.finditer(file.read_text(encoding="utf-8")):
            found[unescaped(m[1])] = None
    return list(found)


def of_qgis() -> list[str]:
    found = {}
    for tool in json.loads((QGIS / "catalog.json").read_text(encoding="utf-8"))["tools"]:
        for key in ("title", "group", "help"):
            found[tool[key]] = None
        for part in ("inputs", "params", "outputs"):
            for e in tool[part]:
                found[e["label"]] = found[e["doc"]] = None
    for file in sorted(QGIS.glob("*.py")):
        for node in ast.walk(ast.parse(file.read_text(encoding="utf-8"))):
            if isinstance(node, ast.Call) and getattr(node.func, "id", "") == "tr" and node.args:
                if not isinstance(node.args[0], ast.Constant):
                    raise SystemExit(f"{file.name}:{node.lineno}: tr() of a text that is not written there")
                found[node.args[0].value] = None
    return [t for t in found if t.strip()]


TEXTS = {"app": of_app, "qgis": of_qgis}


def places(text: str) -> list[str]:
    return sorted(re.findall(r"\{\w*\}|</?\w+>", text))


def read(of: str, language: str) -> dict:
    file = FOLDERS[of] / f"{language}.json"
    return json.loads(file.read_text(encoding="utf-8")) if file.is_file() else {}


def add(of: str, language: str, source: list, translated: list) -> None:
    if len(source) != len(translated):
        raise SystemExit(f"{len(source)} texts and {len(translated)} translations")
    wrong = [t for t, w in zip(source, translated) if not w.strip() or places(t) != places(w)]
    if wrong:
        raise SystemExit("empty, or not with the same {places} and <tags>:\n" + "\n".join(wrong))
    have = {**read(of, language), **dict(zip(source, translated))}
    # (in the order they are met, without those no longer used)
    kept = {t: have[t] for t in TEXTS[of]() if t in have}
    FOLDERS[of].mkdir(exist_ok=True)
    (FOLDERS[of] / f"{language}.json").write_text(
        json.dumps(kept, ensure_ascii=False, indent=0) + "\n", encoding="utf-8", newline="\n")


def left(name: str) -> None:
    """The texts the interface still writes in English only (tests left out)."""
    total = 0
    for file in app_files():
        shown = file.relative_to(APP / "src").as_posix()
        if name and shown != name:
            continue
        text = file.read_text(encoding="utf-8").split("\n#[cfg(test)]\nmod ")[0]
        found = [m for m in PLAIN.finditer(text) if re.search(r"[A-Za-z]{2}", re.sub(r"\{[^}]*\}", "", m[1]))]
        total += len(found)
        if name:
            for m in found:
                print(f"{text.count(chr(10), 0, m.start()) + 1}: {unescaped(m[1])[:120]}")
        elif found:
            print(f"{len(found):5} {shown}")
    print(f"{total} texts")


def main() -> int:
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("of", nargs="?", choices=tuple(FOLDERS), help="app or qgis (both)")
    a.add_argument("--check", action="store_true")
    a.add_argument("--missing", nargs=2, metavar=("LANGUAGE", "FILE"))
    a.add_argument("--add", nargs=3, metavar=("LANGUAGE", "TEXTS", "TRANSLATIONS"))
    a.add_argument("--left", nargs="?", const="", metavar="FILE")
    a = a.parse_args()
    if (a.missing or a.add) and not a.of:
        raise SystemExit("of the app or of qgis?")
    if a.left is not None:
        left(a.left)
        return 0
    if a.missing:
        have = read(a.of, a.missing[0])
        lacking = [t for t in TEXTS[a.of]() if t not in have]
        Path(a.missing[1]).write_text(json.dumps(lacking, ensure_ascii=False, indent=0) + "\n", encoding="utf-8")
        print(f"{len(lacking)} texts")
        return 0
    if a.add:
        add(a.of, a.add[0], *(json.loads(Path(f).read_text(encoding="utf-8")) for f in a.add[1:]))
    bad = False
    for of in [a.of] if a.of else FOLDERS:
        known = TEXTS[of]()
        lacks = {lang: sum(t not in have for t in known) for lang in LANGUAGES for have in [read(of, lang)]}
        print(f"{of}: {len(known)} texts; lacking: " + ", ".join(f"{k} {v}" for k, v in lacks.items()))
        bad |= any(lacks.values())
    return 1 if a.check and bad else 0


if __name__ == "__main__":
    sys.exit(main())
