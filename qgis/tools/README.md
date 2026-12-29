# The tools of the QGIS plugin

What a person reviewed of each tool, a file per subject. `tools/make_qgis_catalog.py` joins it with the operators'
signatures, their labels and their subjects (the tool's group), into `provider/terraflux_processing/catalog.json`.

**Every operator is in a tool or in `left_out.toml`, with the reason**: the generator lists those in neither, and
`--check` fails while there is one.

## The keys of a `[[tool]]`

| Key | What it is |
|---|---|
| `op` | the operator (of several: the one whose page the help opens) |
| `name` | the tool's name for QGIS (default: the operator's, `metrics.patch` is `metrics_patch`); needed for a second tool of one operator, and for a tool of several |
| `title` | the name people read (default: the operator's label in Terraflux) |
| `help` | what it does, in a sentence or two |
| `tags` | words to find it by |
| `shared` | groups of `[shared.*]` (of any file) whose names, docs, defaults, limits, kinds, geometry and hidden settings it takes; what the tool says itself wins |
| `shown` | the settings always shown, in order; the others go to "Advanced parameters" |
| `hidden` | inputs and settings left out: they do not fit a form, or make no sense in QGIS |
| `only`, `only_outputs` | the inputs and settings, and the outputs, that are kept, when most are left out |
| `skip` | outputs left out |
| `create` | the outputs made by default (default: the first) |
| `names`, `docs` | the labels and the help of inputs and settings (default: from the operator's) |
| `output_names`, `output_docs`, `output_geometry` | the same of the outputs |
| `renamed` | the label of an input that has the name of a setting |
| `defaults` | of the settings, where the operator's help tells none (a yes or no needs one). It must be the operator's own default, or the results differ from it; `""`: none |
| `kinds` | of a setting: `list`, `value` (a number, a word, or a list of several), `text`, `by_class` ("1: 120, 2: 35", or one number for all), `table` (a table's file), `integer`, `number` |
| `limits` | `[least, largest]` |
| `fields` | a setting that is a field, and the input it is of |
| `geometry` | of an input: `point`, `line` or `polygon` |
| `kinds_inputs`, `kinds_outputs` | of a port of any type, what it is: inputs `raster`, `layers`, `vector`, `table`; outputs `map`, `vector`, `table`, `number` |
| `layers` | an input of several rasters: `names` (told apart by the layers' names), `dates` (the year in each name) or `order` (as listed) |
| `required` | inputs the form must ask for though the operator can do without |
| `needs` | an output and the inputs or settings without which there is none |
| `sets` | an output and the settings it turns on when it is asked for |
| `extra` | the inputs of an operator that takes any (raster.calc's maps): `{ a = "map", n = "number" }` |
| `said` | the outputs of text or of yes and no to show (numbers always are) |

## A tool of several operators

What passes between operators in memory (objects, graphs, models, transitions) is not a file QGIS can hold: the tool is
then a small model, from files to files. Only the operators that the results asked for need are run.

- `nodes`: the operators, by a name; `wires`: `"node.input" = "node.output"`; `fixed`: settings not shown.
- `inputs`, `settings`, `results`: what the form shows, `name = "node.port"`, or a list of ports that take the same value.
- `main`: the node whose ports nothing here speaks of are shown too, by their own names.
- `optional`: inputs only some of the results need.
- `flow`: a flow of `[flows.*]` made for many tools: the operators around the tool's own, which is its node `do` and its
  `main`. What the tool says itself is added to it and wins; a node, a result or a wire set to `""` is taken out.

## Adding one

1. Write it in the file of its subject, and give it data in `../tests/data/<subject>.py`: small, with every input and the
   settings its outputs need, so that every result is made. What a tool wrote feeds another by a function
   (`lambda done: done["ml_fit_maps"]["OUTPUT_MODEL"]`).
2. `python tools/make_qgis_catalog.py` (with `--ops` and the output of `terraflux ops --json` for operators newer than the
   last release).
3. Run its tests in QGIS (`../README.md`).
