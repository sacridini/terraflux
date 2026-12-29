//! Tables as the viewer shows them: their rows filtered (by text, or a condition on a column such as
//! `area > 1`) and sorted by a column, as many as they are (only those in view are laid out), and drawn as charts
//! of several columns at once ([`crate::charts`]).

use std::collections::BTreeSet;

use egui::{RichText, Ui, Vec2};
use terraflux_ops::Table;

use crate::charts::Chart;

/// How a table is shown: its sort (a column, ascending), its filter, and its chart.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TableState {
    pub sort: Option<(usize, bool)>,
    pub filter: String,
    pub chart: Chart,
}

/// A number as a table shows it: up to 6 decimals without trailing zeros, NA for none.
pub fn cell(x: f64) -> String {
    if x.is_nan() {
        return "NA".into();
    }
    let s = format!("{x:.6}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// A cell of a table as shown: its name when its column names its numbers (the files of a folder), else the number.
pub fn cell_of(t: &Table, j: usize, x: f64) -> String {
    t.columns.get(j).and_then(|c| t.label(c, x)).map_or_else(|| cell(x), String::from)
}

/// What a condition compares a column with: a number, or (a column of names) a name.
enum Target {
    Number(f64),
    Name(String),
}

/// A condition on a column: its index, the comparison and the number, or the name for a column of names
/// (`cover = forest`, case ignored, quotes optional).
fn condition(t: &Table, filter: &str) -> Option<Result<(usize, &'static str, Target), String>> {
    // the longest operators first
    let op = ["<=", ">=", "!=", "==", "<", ">", "="].into_iter().find(|op| filter.contains(op))?;
    let (name, value) = filter.split_once(op)?;
    let name = name.trim();
    let Some(j) = t.columns.iter().position(|c| c.eq_ignore_ascii_case(name)) else {
        return Some(Err(format!("no column {name:?}")));
    };
    let value = value.trim();
    if t.is_text(&t.columns[j]) && !value.eq_ignore_ascii_case("na") {
        let name = value.trim_matches(['"', '\'']);
        return Some(Ok((j, op, Target::Name(name.to_lowercase()))));
    }
    let v = if value.eq_ignore_ascii_case("na") {
        f64::NAN
    } else {
        match value.parse::<f64>() {
            Ok(v) => v,
            Err(_) => return Some(Err(format!("{value:?} is no number"))),
        }
    };
    Some(Ok((j, op, Target::Number(v))))
}

/// The rows a state shows, in its order: those the filter keeps (every word of a text in some cell, or a
/// condition on a column), sorted by its column (NA last).
pub fn rows_shown(t: &Table, st: &TableState) -> Result<Vec<usize>, String> {
    let filter = st.filter.trim();
    let mut rows: Vec<usize> = match condition(t, filter) {
        None if filter.is_empty() => (0..t.rows.len()).collect(),
        None => {
            let words: Vec<String> = filter.to_lowercase().split_whitespace().map(String::from).collect();
            (0..t.rows.len())
                .filter(|&i| {
                    let cells: Vec<String> =
                        t.rows[i].iter().enumerate().map(|(j, &x)| cell_of(t, j, x).to_lowercase()).collect();
                    words.iter().all(|w| cells.iter().any(|c| c == w || c.starts_with(w.as_str())))
                })
                .collect()
        }
        Some(Err(e)) => return Err(e),
        Some(Ok((j, op, Target::Name(name)))) => (0..t.rows.len())
            .filter(|&i| {
                let Some(x) = t.label(&t.columns[j], t.rows[i][j]).map(str::to_lowercase) else { return false };
                match op {
                    "<=" => x <= name,
                    ">=" => x >= name,
                    "<" => x < name,
                    ">" => x > name,
                    "!=" => x != name,
                    _ => x == name,
                }
            })
            .collect(),
        Some(Ok((j, op, Target::Number(v)))) => (0..t.rows.len())
            .filter(|&i| {
                let x = t.rows[i][j];
                if v.is_nan() {
                    return match op {
                        "!=" => !x.is_nan(),
                        "=" | "==" => x.is_nan(),
                        _ => false,
                    };
                }
                match op {
                    "<=" => x <= v,
                    ">=" => x >= v,
                    "<" => x < v,
                    ">" => x > v,
                    "!=" => x != v,
                    _ => x == v,
                }
            })
            .collect(),
    };
    if let Some((j, ascending)) = st.sort
        && j < t.columns.len()
    {
        rows.sort_by(|&a, &b| {
            let (x, y) = (t.rows[a][j], t.rows[b][j]);
            // (a column of names by their characters)
            let c = &t.columns[j];
            let o = match (t.label(c, x), t.label(c, y)) {
                (Some(p), Some(q)) => p.cmp(q),
                _ => x.total_cmp(&y),
            };
            match (x.is_nan(), y.is_nan()) {
                (true, true) => std::cmp::Ordering::Equal,
                (true, false) => std::cmp::Ordering::Greater,
                (false, true) => std::cmp::Ordering::Less,
                _ if ascending => o,
                _ => o.reverse(),
            }
        });
    }
    Ok(rows)
}

/// The rows selected in a table whose rows can be clicked: the one clicked last (`row`), whether the table is to
/// scroll to it, whether a click selected it this frame, all the rows selected (`rows`) and where a range from a
/// shift+click starts (`anchor`).
#[derive(Debug, Clone, Default)]
pub struct Pick {
    pub row: Option<usize>,
    pub scroll: bool,
    pub clicked: bool,
    pub rows: BTreeSet<usize>,
    pub anchor: Option<usize>,
    /// Whether the last click was a plain one (no ctrl, no shift): only that one zooms the view to its row.
    pub plain: bool,
}

/// The keys held at the click of this frame (those of the last button event, else the ones held now).
pub fn click_modifiers(ui: &Ui) -> egui::Modifiers {
    ui.input(|i| {
        i.events
            .iter()
            .rev()
            .find_map(|e| match e {
                egui::Event::PointerButton { modifiers, .. } => Some(*modifiers),
                _ => None,
            })
            .unwrap_or(i.modifiers)
    })
}

impl Pick {
    /// A row clicked (`shown`: the rows in the order they are drawn): alone it is the only one selected; with ctrl
    /// it is toggled; with shift the range from the row clicked before to it is selected (no row before: alone).
    pub fn click(&mut self, shown: &[usize], k: usize, ctrl: bool, shift: bool) {
        self.clicked = true;
        self.plain = !ctrl && !shift;
        let range = self.anchor.filter(|_| shift).and_then(|a| {
            let (i, j) = (shown.iter().position(|&r| r == a)?, shown.iter().position(|&r| r == k)?);
            Some(shown[i.min(j)..=i.max(j)].to_vec())
        });
        if let Some(range) = range {
            if !ctrl {
                self.rows.clear();
            }
            self.rows.extend(range);
            self.row = Some(k);
            return;
        }
        if ctrl {
            if !self.rows.remove(&k) {
                self.rows.insert(k);
            }
            self.row = self.rows.contains(&k).then_some(k).or_else(|| self.rows.iter().next_back().copied());
        } else {
            self.rows.clear();
            self.rows.insert(k);
            self.row = Some(k);
        }
        self.anchor = Some(k);
    }

    /// The selection let go.
    pub fn clear(&mut self) {
        (self.row, self.anchor) = (None, None);
        self.rows.clear();
        self.plain = false;
    }

    /// Every row shown (`shown`: those left by the filter) selected, the first the anchor of a range, the last the
    /// row clicked; none shown: the selection let go.
    pub fn all(&mut self, shown: &[usize]) {
        self.clear();
        self.rows.extend(shown.iter().copied());
        (self.anchor, self.row) = (shown.first().copied(), shown.last().copied());
    }

    /// Whether the view is to zoom to the row clicked: one row left selected by a plain click (ctrl or shift
    /// build a selection, they do not go to a row).
    pub fn zooms(&self) -> bool {
        self.rows.len() == 1 && self.plain
    }

    /// The rows a shape drawn on the map met: they are the selection, or join it (`add`); none found and not
    /// adding: the selection let go. No click on a row: the view stays.
    pub fn area(&mut self, found: &[usize], add: bool) {
        if !add {
            self.clear();
        }
        self.rows.extend(found.iter().copied());
        self.plain = false;
        self.clicked = false;
        if let Some(&k) = found.last() {
            (self.row, self.anchor) = (Some(k), Some(k));
        }
    }

    /// Only this row selected (a feature clicked on the map).
    pub fn only(&mut self, k: usize) {
        self.clear();
        self.rows.insert(k);
        (self.row, self.anchor) = (Some(k), Some(k));
    }
}

/// The rows of the table `t` shown now (as filtered), for the table drawn with `id`: all of them before it is drawn.
pub fn shown_rows(ui: &Ui, t: &Table, id: egui::Id) -> Vec<usize> {
    let st: TableState = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    rows_shown(t, &st).unwrap_or_default()
}

/// A table: the filter and the column drawn above it, then its rows (headers sort them).
pub fn show(ui: &mut Ui, t: &Table, id: egui::Id) {
    show_picking(ui, t, id, None);
}

/// A table whose rows are clicked to select one (`pick`): the row drawn selected, scrolled to when asked.
pub fn show_picking(ui: &mut Ui, t: &Table, id: egui::Id, mut pick: Option<&mut Pick>) {
    let mut st: TableState =
        ui.data(|d| d.get_temp(id)).unwrap_or_else(|| TableState { chart: Chart::first(t), ..Default::default() });
    let shown = rows_shown(t, &st);
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut st.filter)
                .hint_text(t!("filter: words, or a condition (area > 1)"))
                .desired_width(220.0),
        );
        match &shown {
            Ok(r) if r.len() == t.rows.len() => ui.label(RichText::new(t!("{n} rows", n = t.rows.len())).weak()),
            Ok(r) => ui.label(RichText::new(t!("{n} of {n2} rows", n = r.len(), n2 = t.rows.len())).weak()),
            Err(e) => ui.label(RichText::new(e).color(ui.visuals().error_fg_color)),
        };
    });
    let rows = shown.unwrap_or_default();
    crate::charts::show(ui, t, &rows, &mut st.chart, id.with("chart"));
    // the columns as wide as their header and the values of the first rows
    let mono = egui::TextStyle::Monospace.resolve(ui.style());
    let char_w = ui.fonts_mut(|f| f.glyph_width(&mono, '0'));
    let widths: Vec<f32> = (0..t.columns.len())
        .map(|j| {
            let longest = t
                .rows
                .iter()
                .take(500)
                .map(|r| cell_of(t, j, r[j]).len())
                .max()
                .unwrap_or(0)
                .max(t.columns[j].len() + 2);
            (longest as f32 * char_w + 14.0).clamp(48.0, 220.0)
        })
        .collect();
    let row_h = ui.text_style_height(&egui::TextStyle::Monospace) + 4.0;
    egui::ScrollArea::horizontal().id_salt(id.with("h")).auto_shrink([false, true]).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (j, c) in t.columns.iter().enumerate() {
                let arrow = match st.sort {
                    Some((k, true)) if k == j => " ^",
                    Some((k, false)) if k == j => " v",
                    _ => "",
                };
                // drawn as the cells are, from the left
                let (rect, b) = ui.allocate_exact_size(Vec2::new(widths[j], row_h + 2.0), egui::Sense::click());
                let colour = if b.hovered() { crate::theme::accent() } else { ui.visuals().strong_text_color() };
                ui.painter().text(
                    egui::pos2(rect.left() + 4.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    format!("{c}{arrow}"),
                    egui::TextStyle::Body.resolve(ui.style()),
                    colour,
                );
                if b.on_hover_text(t!("sort by it (again: the other way, then not)")).clicked() {
                    st.sort = match st.sort {
                        Some((k, true)) if k == j => Some((j, false)),
                        Some((k, false)) if k == j => None,
                        _ => Some((j, true)),
                    };
                }
            }
        });
        ui.separator();
        let mut area = egui::ScrollArea::vertical().id_salt(id.with("v")).auto_shrink([false, false]);
        // (the selected row one row under the top, when it is shown)
        if let Some(p) = pick.as_deref_mut().filter(|p| p.scroll) {
            p.scroll = false;
            if let Some(at) = p.row.and_then(|r| rows.iter().position(|&x| x == r)) {
                area = area.vertical_scroll_offset(at.saturating_sub(1) as f32 * (row_h + ui.spacing().item_spacing.y));
            }
        }
        let sense = if pick.is_some() { egui::Sense::click() } else { egui::Sense::hover() };
        area.show_rows(ui, row_h, rows.len(), |ui, range| {
            for k in range {
                let r = &t.rows[rows[k]];
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(widths.iter().sum(), row_h), sense);
                let chosen = pick.as_deref().is_some_and(|p| p.rows.contains(&rows[k]));
                if chosen {
                    ui.painter().rect_filled(rect, 0.0, ui.visuals().selection.bg_fill);
                } else if k % 2 == 1 {
                    ui.painter().rect_filled(rect, 0.0, ui.visuals().faint_bg_color);
                } else if resp.hovered() && pick.is_some() {
                    ui.painter().rect_filled(rect, 0.0, ui.visuals().widgets.hovered.weak_bg_fill);
                }
                if pick.is_some() {
                    let said: Vec<String> = r.iter().enumerate().map(|(j, &x)| cell_of(t, j, x)).collect();
                    resp.widget_info(|| {
                        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, chosen, said.join(" "))
                    });
                }
                if resp.clicked()
                    && let Some(p) = pick.as_deref_mut()
                {
                    let m = click_modifiers(ui);
                    p.click(&rows, rows[k], m.command, m.shift);
                    // (the keyboard is the table's now: ctrl+A selects its rows)
                    resp.request_focus();
                }
                let mut x = rect.left() + 4.0;
                for (j, &w) in widths.iter().enumerate() {
                    ui.painter().text(
                        egui::pos2(x, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        cell_of(t, j, r[j]),
                        mono.clone(),
                        ui.visuals().text_color(),
                    );
                    x += w;
                }
            }
        });
    });
    ui.data_mut(|d| d.insert_temp(id, st));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> Table {
        Table {
            columns: vec!["class".into(), "area".into(), "np".into()],
            rows: vec![vec![1.0, 2.5, 3.0], vec![2.0, f64::NAN, 1.0], vec![11.0, 0.5, 7.0]],
            ..Default::default()
        }
    }

    #[test]
    fn filtered_and_sorted() {
        let t = table();
        let st = |filter: &str, sort| TableState { filter: filter.into(), sort, chart: Default::default() };
        assert_eq!(rows_shown(&t, &st("", None)).unwrap(), [0, 1, 2]);
        assert_eq!(rows_shown(&t, &st("area > 1", None)).unwrap(), [0]);
        assert_eq!(rows_shown(&t, &st("AREA <= 2.5", None)).unwrap(), [0, 2]);
        assert_eq!(rows_shown(&t, &st("area = NA", None)).unwrap(), [1]);
        assert_eq!(rows_shown(&t, &st("np != 1", Some((2, false)))).unwrap(), [2, 0]);
        // words: a cell that is it or starts with it
        assert_eq!(rows_shown(&t, &st("1", None)).unwrap(), [0, 1, 2]);
        assert_eq!(rows_shown(&t, &st("na", None)).unwrap(), [1]);
        // NA last whichever the order
        assert_eq!(rows_shown(&t, &st("", Some((1, true)))).unwrap(), [2, 0, 1]);
        assert_eq!(rows_shown(&t, &st("", Some((1, false)))).unwrap(), [0, 2, 1]);
        assert!(rows_shown(&t, &st("size > 1", None)).is_err());
        assert!(rows_shown(&t, &st("area > big", None)).is_err());
        assert_eq!(cell(2.0), "2");
        assert_eq!(cell(0.1234567), "0.123457");
        assert_eq!(cell(f64::NAN), "NA");
    }
}
