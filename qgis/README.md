# Terraflux in QGIS

A Processing provider: Terraflux's tools in QGIS's toolbox, model designer, batch runs and Python, computed by the
Terraflux installed on the computer, in another process.

- `terraflux/`: the plugin that goes into a QGIS profile. A thin loader: it finds Terraflux and loads the tools that come
  with it, so they are always those of the version installed.
- `provider/terraflux_processing/`: the tools, shipped with Terraflux. `catalog.json` is generated: do not edit it.
- `tools/`: what a person reviewed of each tool (title, help, labels, defaults, what is advanced), a file per subject. How
  to add one is in its README.
- `tests/run.py`: the tests, run by QGIS's own Python:

      "C:\Program Files\QGIS 3.34.14\bin\python-qgis-ltr.bat" qgis\tests\run.py

  They use the Terraflux installed; `TERRAFLUX_EXE` names another one, and `TERRAFLUX_QGIS_TOOLS` another folder of tools.

  To run only some of the tools, or the suite in parts at the same time, name the files of their data
  (`tests/every_tool.py`, `tests/data/*.py`) in `TERRAFLUX_QGIS_DATA`, as `vector,raster`, and part of their names in
  `TERRAFLUX_QGIS_ONLY`.

  Every tool runs with every result it can give, and must give what the operator gives with its own defaults. The
  versions it is for: 3.34, 3.40, 3.44 and 4.4 (`qgis-test` in `.github/workflows/release.yml` runs them all). A new QGIS
  goes into that list when it comes out; the oldest leaves it only with a word in the changelog.

Terraflux puts the plugin into QGIS's profiles (`terraflux qgis install`, *Help > QGIS plugin...*), checks and repairs it:
`crates/app/src/qgis_plugin.rs`.

The plan and its stages are in `IDEAS.md` ("O Terraflux dentro do QGIS").
