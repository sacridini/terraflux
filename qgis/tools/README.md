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
| `lines` | the settings of text written in several lines |
| `drawn` | a setting drawn on the map (its kind one of the four below), and the raster input it is drawn over: `{ cut = "map" }` |
| `saved` | a setting of kind `json` that takes a model saved by the Python library: its `"op"`, or `"op:setting"` |
| `fields` | a setting that is a field, and the input it is of |
| `geometry` | of an input: `point`, `line` or `polygon` |
| `kinds_inputs`, `kinds_outputs` | of a port of any type, what it is: inputs `raster`, `layers`, `vector`, `table`, `layer` (a vector layer or a raster, whichever is given); outputs `map`, `vector`, `table`, `number` |
| `layers` | an input of several rasters: `names` (told apart by the layers' names), `dates` (the year in each name) or `order` (as listed) |
| `required` | inputs the form must ask for though the operator can do without |
| `needs` | an output and the inputs or settings without which there is none |
| `sets` | an output and the settings it turns on when it is asked for |
| `extra` | the inputs of an operator that takes any (raster.calc's maps): `{ a = "map", n = "number" }` |
| `said` | the outputs of text or of yes and no to show (numbers always are) |

### The kinds of a setting

| Kind | What the form has | What the operator gets |
|---|---|---|
| `bool`, `choice`, `integer`, `number`, `text` | as its type says (the default) | the value |
| `list` | `1, 2, 3` | a list |
| `value` | `3`, `auto` or `1, 2, 3` | a number, a word or a list |
| `by_class` | `1: 120, 2: 35`, or a number for all | `{"1": 120, "2": 35}` |
| `pairs` | `marsh: wet, water: wet` | `{"marsh": "wet", "water": "wet"}` |
| `by_line` | several lines | a list with each line, or the text of the only one |
| `written` | JSON, `{"edge_width": 2}` | the object |
| `file`, `folder` | a file or a folder | its path |
| `json` | a JSON file | what it holds (see `saved`) |
| `table` | a table | the path of its file |
| `rows`, `records` | a table | a row as an object, `[{name: "a", low: 1}, ...]` (`records`: all of it text) |
| `lists` | a table | a row as a list, `[["a", 1, 2], ...]` |
| `grouped` | a table of two columns | `{"bird": ["forest", "grass"]}` |
| `nested` | a table of three columns | `{"1": {"soil": 60}}` |
| `matrix`, `counts`, `markov`, `patches`, `demand`, `regional_demand`, `types`, `futures_*` | a table | the shape a simulation reads (each is a function of `model.py`) |
| `merge_lines`, `cut_lines`, `delete_points`, `absorb_points` | a layer of lines or points | the edits of objects they ask for, in the coordinates of the raster (`drawn`) |

Results that only live in memory are written as tables too, when `kinds_outputs` says what they are: `index_lists`
(Biodiverse's lists), `folds`, `markov`, `demand`, `patches` and others of `WRITTEN` in the generator.

## A tool of several operators

What passes between operators in memory (objects, graphs, models, transitions) is not a file QGIS can hold: the tool is
then a small model, from files to files. Only the operators that the results asked for need are run.

- `nodes`: the operators, by a name; `wires`: `"node.input" = "node.output"`; `fixed`: settings not shown.
- `wires` may give a list, `"do.basedata" = ["records.basedata", "ranges.basedata"]`: the first whose node is there counts.
- `when`: a node that is there only when an input or a setting is given (`"tree"`), or not given (`"!tree"`); a list: all.
- `or_else`: an input that takes another's layer when it is empty; `given`: the value of a node's input, always the same.
- `loops`: nodes run step after step: `[tool.loops.years]` with `nodes`, `carry` (what each step hands to the next) and
  `collect` (what is kept of every step). Its ports are `years.times` and the names it carries and collects; the nodes read
  `@step` and `@name`.
- A place may be inside a setting (`step.allocation.scale`), all the settings of a node from a table (`node.*`), or, for an
  operator that takes inputs of any name, each layer of a list by its own (`node.*`).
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
   A tool that needs the internet, or a program that does not come with QGIS, goes in `NOT_RUN` of `../tests/run.py`, and
   is run by hand.
3. Run its tests in QGIS (`../README.md`).
