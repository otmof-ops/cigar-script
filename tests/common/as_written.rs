// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
//! The reader of a program's error output that `cigar run` showed run-time
//! errors through, before a program carried its own map (cig's decision
//! 0021): it stood between the program and the terminal and rewrote each
//! place from the lowered text to the file as written.
//!
//! It is kept here as the reference. A program that carries its map shows
//! its errors as written by itself, and `tests/corpus.rs` holds what it
//! shows to what this reader makes of the same program without the map.

/// The offset of each line's start.
fn line_starts(text: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(text.match_indices('\n').map(|(i, _)| i + 1))
        .collect()
}

/// The text of line `n` (1-based), without its line end.
fn line_of(text: &str, starts: &[usize], n: usize) -> Option<String> {
    let s = *starts.get(n.checked_sub(1)?)?;
    let e = starts.get(n).map(|e| e - 1).unwrap_or(text.len());
    Some(text.get(s..e.max(s))?.trim_end_matches('\r').to_string())
}

/// Line and column (1-based, in characters) of an offset.
fn line_col(text: &str, starts: &[usize], at: usize) -> (usize, usize) {
    let line = starts.partition_point(|&s| s <= at);
    let col = text
        .get(starts[line - 1]..at)
        .map(|t| t.chars().count())
        .unwrap_or(0)
        + 1;
    (line, col)
}

/// A program's error output, line by line, with each place cig shows in the
/// lowered text (`--> file:L:C`, the line, the caret) rewritten to the file
/// as written. A place in what cigar appended after the file is left as it
/// is.
pub struct AsWritten<'a> {
    map: &'a cigarscript::check::SourceMap,
    written: &'a str,
    lowered: &'a str,
    /// The offset of each line's start, in the lowered text and as written.
    ls: Vec<usize>,
    ws: Vec<usize>,
    /// What a line that names a place in the file starts with.
    arrow: String,
    /// An error being rewritten: its lowered offset, and where it is written.
    open: Option<(usize, usize, usize, usize, bool)>,
}

impl<'a> AsWritten<'a> {
    /// For the file shown as `name`, lowered to `lowered` from `written`.
    pub fn new(
        name: &str,
        map: &'a cigarscript::check::SourceMap,
        lowered: &'a str,
        written: &'a str,
    ) -> AsWritten<'a> {
        AsWritten {
            map,
            written,
            lowered,
            ls: line_starts(lowered),
            ws: line_starts(written),
            arrow: format!("  --> {name}:"),
            open: None,
        }
    }

    /// One line of the output, without its line end, as it is to be shown.
    pub fn line(&mut self, line: &str) -> String {
        let (map, written, lowered) = (self.map, self.written, self.lowered);
        if let Some(rest) = line.strip_prefix(&self.arrow) {
            let mut nums = rest.splitn(2, ':').map(|n| n.trim().parse::<usize>().ok());
            if let (Some(Some(l)), Some(Some(c))) = (nums.next(), nums.next()) {
                let at = self.ls.get(l.wrapping_sub(1)).and_then(|&s| {
                    let t = lowered.get(s..)?;
                    Some(
                        s + t
                            .char_indices()
                            .nth(c.saturating_sub(1))
                            .map(|(i, _)| i)
                            .unwrap_or(0),
                    )
                });
                if let Some((p, o)) = at.and_then(|p| map.original(p).map(|o| (p, o))) {
                    let own = map.written(p);
                    let (wl, mut wc) = line_col(written, &self.ws, o);
                    if !own {
                        // Text the lowering wrote: the whole statement.
                        let text = line_of(written, &self.ws, wl).unwrap_or_default();
                        wc = text.chars().take_while(|c| c.is_whitespace()).count() + 1;
                    }
                    self.open = Some((p, o, wl, wc, own));
                    return format!("{}{wl}:{wc}", self.arrow);
                }
            }
            self.open = None;
        } else if let Some((p, o, wl, wc, own)) = self.open {
            let gutter = line
                .find(" |")
                .filter(|&i| line[..i].trim().chars().all(|c| c.is_ascii_digit()));
            match gutter {
                Some(i) if !line[..i].trim().is_empty() => {
                    // `L | text`: the line as written.
                    let text = line_of(written, &self.ws, wl).unwrap_or_default();
                    return format!("{:>w$} | {text}", wl, w = i);
                }
                Some(i) if line[i + 2..].trim_start().starts_with('^') => {
                    // The caret, under the same thing in the line as written.
                    let text = line_of(written, &self.ws, wl).unwrap_or_default();
                    let carets = line[i + 2..].trim().chars().filter(|c| *c == '^').count();
                    let len = if own {
                        let end = map
                            .original(p + carets)
                            .filter(|e| *e > o)
                            .unwrap_or(o + carets);
                        written
                            .get(o..end)
                            .map(|t| t.lines().next().unwrap_or("").chars().count())
                            .unwrap_or(1)
                    } else {
                        text.trim().chars().count()
                    };
                    self.open = None;
                    return format!(
                        "{} | {}{}",
                        " ".repeat(i),
                        " ".repeat(wc - 1),
                        "^".repeat(len.max(1))
                    );
                }
                Some(_) => {}
                None => self.open = None,
            }
        }
        line.to_string()
    }
}

/// A whole error output read through [`AsWritten`], line ends kept.
pub fn read(places: &mut AsWritten<'_>, stderr: &str) -> String {
    stderr
        .split_inclusive('\n')
        .map(|l| {
            let body = l.trim_end_matches(['\n', '\r']);
            format!("{}{}", places.line(body), &l[body.len()..])
        })
        .collect()
}
