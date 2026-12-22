// SPDX-License-Identifier: GPL-3.0-only
//! OCR-15. Editable grid, paged in both dimensions. Export always uses the entire table.
use super::{card::Act, controls::Edit, draw::Brush, *};
use crate::overlay::geometry::SelRect as R;
pub(super) const FORMATS: [&str; 4] = ["TSV", "CSV", "Markdown", "LaTeX"];
#[derive(Default)]
pub(super) struct Table {
    pub rows: Vec<Vec<String>>,
    pub format: usize,
    pub editing: Option<(usize, usize)>,
    pub top: usize,
    pub left: usize,
    pub visible: usize,
    pub columns: usize,
}
impl Table {
    pub fn formatted(&self) -> String {
        let mut lines = Vec::new();
        for (idx, row) in self.rows.iter().enumerate() {
            let cells = row
                .iter()
                .map(|s| match self.format {
                    1 => format!("\"{}\"", s.replace('"', "\"\"")),
                    2 => s.replace('\\', r"\\").replace('|', r"\|").replace('\n', "<br>"),
                    3 => escape_tex(s),
                    _ => s.replace(['\r', '\n', '\t'], " "),
                })
                .collect::<Vec<_>>();
            match self.format {
                1 => lines.push(cells.join(",")),
                2 => {
                    lines.push(format!("| {} |", cells.join(" | ")));
                    if idx == 0 {
                        lines.push(format!("|{}", " --- |".repeat(row.len())))
                    }
                }
                3 => {
                    if idx == 0 {
                        lines.push(format!(r"\begin{{tabular}}{{{}}}", "l".repeat(row.len())))
                    }
                    lines.push(format!(r"{} \\", cells.join(" & ")));
                }
                _ => lines.push(cells.join("\t")),
            }
        }
        if self.format == 3 {
            lines.push(r"\end{tabular}".into())
        }
        lines.join("\r\n")
    }
    pub fn finish(&mut self, out: &mut Edit, save: bool) {
        if let Some((i, j)) = self.editing.take() {
            if save && let Some(cell) = self.rows.get_mut(i).and_then(|r| r.get_mut(j)) {
                *cell = out.text();
            }
            out.place(None);
        }
    }
    fn ncol(&self) -> usize {
        self.rows.first().map_or(0, Vec::len)
    }
    pub fn page(&mut self, a: Act) {
        match a {
            Act::Previous => self.top = self.top.saturating_sub(self.visible),
            Act::Next if self.top + self.visible < self.rows.len() => self.top += self.visible,
            Act::Left => self.left = self.left.saturating_sub(self.columns),
            Act::Right if self.left + self.columns < self.ncol() => self.left += self.columns,
            _ => {}
        }
    }
    pub fn draw(&mut self, b: &mut Brush, r: R) {
        let bar = b.px(34);
        let row_h = b.px(35);
        self.visible = ((r.h - bar) / row_h).max(1) as usize;
        self.columns = ((r.w / b.px(117)).max(1) as usize).min(self.ncol().max(1));
        let cw = r.w / self.columns as i32;
        let end = (self.top + self.visible).min(self.rows.len());
        let right = (self.left + self.columns).min(self.ncol());
        for i in self.top..end {
            let y = r.y + (i - self.top) as i32 * row_h;
            if i == 0 {
                b.fill(rect(r.x, y, r.w, row_h), 4, b.p.row_hover)
            }
            for j in self.left..right {
                let x = r.x + (j - self.left) as i32 * cw;
                let cell = rect(x, y, cw, row_h);
                let selected = self.editing == Some((i, j));
                b.hit(cell, Act::Cell(i, j), selected);
                if let Some(s) = self.rows[i].get(j)
                    && !selected
                {
                    b.text(rect(x + b.px(7), y, cw - b.px(14), row_h), s, b.p.text, i == 0, false);
                }
                if j != self.left {
                    b.fill(rect(x, y, 1, row_h), 0, b.p.divider)
                }
            }
            b.line(r.x, y + row_h - 1, r.w);
        }
        let y = r.y + r.h - bar;
        let label = format!(
            "{}–{} / {}   ×   {}–{} / {}",
            self.top + 1,
            end,
            self.rows.len(),
            self.left + 1,
            right,
            self.ncol()
        );
        b.text(
            rect(r.x + b.px(5), y, r.w - 4 * bar, bar),
            &label,
            b.p.text_dim,
            false,
            false,
        );
        if self.top > 0 {
            b.button(rect(r.x + r.w - 4 * bar, y, bar, bar), Act::Previous, Icon::Up, false)
        }
        if end < self.rows.len() {
            b.button(rect(r.x + r.w - 3 * bar, y, bar, bar), Act::Next, Icon::Down, false)
        }
        if self.left > 0 {
            b.text_button(rect(r.x + r.w - 2 * bar, y, bar, bar), Act::Left, "←")
        }
        if right < self.ncol() {
            b.text_button(rect(r.x + r.w - bar, y, bar, bar), Act::Right, "→")
        }
    }
}
impl Card {
    pub fn edit_cell(&mut self, i: usize, j: usize) {
        let t = &mut self.table;
        if let Some(col) = t.rows.get(i).and_then(|r| r.get(j)) {
            self.out.set(col);
            t.editing = Some((i, j));
            self.arrange();
            self.out.select();
        }
    }
    pub fn next_cell(&mut self, enter: bool) {
        let Some((i, j)) = self.table.editing else { return };
        self.table.finish(&mut self.out, true);
        let t = &mut self.table;
        let (row, col) = if enter {
            (i + 1, j)
        } else if j + 1 >= t.ncol() {
            (i + 1, 0)
        } else {
            (i, j + 1)
        };
        if row >= t.rows.len() {
            self.refresh();
            return;
        }
        if row >= t.top + t.visible {
            t.top = row;
        }
        if !(t.left..t.left + t.columns).contains(&col) {
            t.left = col;
        }
        self.edit_cell(row, col);
    }
}
fn escape_tex(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '\\' => out.push_str(r"\textbackslash{}"),
            '^' => out.push_str(r"\textasciicircum{}"),
            '~' => out.push_str(r"\textasciitilde{}"),
            '#' | '$' | '%' | '&' | '_' | '{' | '}' => {
                out.push('\\');
                out.push(c)
            }
            '\n' | '\r' => out.push(' '),
            _ => out.push(c),
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats_keep_all_cells() {
        let mut t = Table {
            rows: vec![vec!["x,y".into(), "a|b".into()], vec!["50%".into(), "\"x\"".into()]],
            ..Default::default()
        };
        assert_eq!(t.formatted(), "x,y\ta|b\r\n50%\t\"x\"");
        t.format = 1;
        assert_eq!(t.formatted(), "\"x,y\",\"a|b\"\r\n\"50%\",\"\"\"x\"\"\"");
        t.format = 2;
        assert!(t.formatted().contains("a\\|b"));
        t.format = 3;
        assert!(t.formatted().contains("50\\%"));
    }
}
