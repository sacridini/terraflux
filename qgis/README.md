# Terraflux in QGIS

A Processing provider: Terraflux's tools in QGIS's toolbox, model designer, batch runs and Python, computed by the
Terraflux installed on the computer, in another process.

- `terraflux/`: the plugin that goes into a QGIS profile. A thin loader: it finds Terraflux and loads the tools that come
  with it, so they are always those of the version installed.
- `provider/terraflux_processing/`: the tools, shipped with Terraflux. `catalog.json` is generated: do not edit it.
- `tools.toml`: what a person reviewed of each tool (title, help, labels, defaults, what is advanced). To add a tool, add
  it here, run `python tools/make_qgis_catalog.py` (with `--ops` and the output of `terraflux ops --json` for operators
  newer than the last release) and give it data in `tests/every_tool.py`. A tool can also be a small model of several
  operators (`nodes`, `wires`...: see the ones at the end of the file).
- `provider/terraflux_processing/words/`: the texts in Portuguese and Spanish (the loader's are in `terraflux/words.py`).
  After a text changes or a tool is added, `python tools/words.py qgis` tells what each language lacks, `--missing`
  writes it to a file and `--add` puts the translations in. In any other language QGIS shows the English.
- `tests/run.py`: the tests, run by QGIS's own Python:

      "C:\Program Files\QGIS 3.34.14\bin\python-qgis-ltr.bat" qgis\tests\run.py

  They use the Terraflux installed; `TERRAFLUX_EXE` names another one, and `TERRAFLUX_QGIS_TOOLS` another folder of tools.

  Every tool runs with every result it can give, and must give what the operator gives with its own defaults. The
  versions it is for: 3.34, 3.40, 3.44 and 4.4 (`qgis-test` in `.github/workflows/release.yml` runs them all). A new QGIS
  goes into that list when it comes out; the oldest leaves it only with a word in the changelog.

Terraflux puts the plugin into QGIS's profiles (`terraflux qgis install`, *Help > QGIS plugin...*), checks and repairs it:
`crates/app/src/qgis_plugin.rs`.

The plan and its stages are in `IDEAS.md` ("O Terraflux dentro do QGIS").
