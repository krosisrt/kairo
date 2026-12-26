//! Excel workbooks (`.xlsx`, `.xlsm`), read-only (OCU-67): a sheet as rows of text for the table
//! view, and a workbook as text for the index.
//!
//! calamine reads the values, formulas and number formats; which rows and columns are hidden it
//! doesn't say, so `read_hidden` reads that from the sheet itself. A number keeps its plain value
//! (what sorts and adds up) beside the text Excel shows for it; a date is always written ISO.

use std::collections::HashMap;
use std::io::{BufReader, Cursor};
use std::path::Path;
use std::sync::Arc;

use anyhow::{anyhow, bail, Result};
use calamine::{DataRef, ExcelDateTime, Reader, SheetType, SheetVisible, Style, Xlsx, XlsxError};
use quick_xml::events::{BytesStart, Event};
use serde::Serialize;
use ssfmt::{FormatOptions, NumberFormat};
use zip::ZipArchive;

pub const EXTENSIONS: &[&str] = &["xlsx", "xlsm"];

pub fn is_workbook(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// Excel's own lock file beside an open workbook (`~$name.xlsx`): never a workbook.
pub fn is_lock_file(name: &str) -> bool {
    name.starts_with("~$")
}

/// A sheet is read up to this many cells (as many as a JSON list, see `table/json.ts`).
pub const MAX_CELLS: usize = 5_000_000;
/// The index keeps this much of a workbook's text.
pub const MAX_INDEX_BYTES: usize = 10 * 1024 * 1024;
/// Larger files are not read, nor files that unpack to more: a small one can hold gigabytes. The
/// index, which reads files nobody asked to open, stops sooner.
const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;
const MAX_UNPACKED_MB: u64 = 2048;
const MAX_INDEXED_MB: u64 = 512;
/// A sheet's values are read up to this much text, and so are its formulas: a workbook keeps a text
/// once however many cells show it, so a small file can ask for gigabytes.
const MAX_SHEET_BYTES: usize = 256 * 1024 * 1024;
/// Excel's own sizes: nothing beyond them is hidden.
const MAX_ROWS: u32 = 1_048_576;
const MAX_COLS: usize = 16_384;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SheetInfo {
    pub name: String,
    pub hidden: bool,
}

/// One sheet's used part: rows without any cell are left out, and so are the empty columns before
/// the first used one.
#[derive(Debug, Default, Serialize)]
pub struct Sheet {
    /// The first column's place in the sheet, from 0 (A).
    pub first_col: usize,
    /// Plain values. A row ends at its last cell.
    pub rows: Vec<Vec<String>>,
    /// Each row's number in Excel, from 1.
    pub numbers: Vec<u32>,
    /// What Excel shows where that differs from the value, laid out as `rows` (rows and row ends
    /// without any are cut); empty when there is none.
    pub shown: Vec<Vec<Option<String>>>,
    /// The cells' formulas, with their "=", laid out the same way.
    pub formulas: Vec<Vec<Option<String>>>,
    /// The hidden ones, as places in `rows` and in the columns.
    pub hidden_rows: Vec<usize>,
    pub hidden_cols: Vec<usize>,
    /// The sheet has more than `MAX_CELLS` cells or `MAX_SHEET_BYTES` of text.
    pub truncated: bool,
}

type Bytes = Arc<[u8]>;
type Book = Xlsx<Cursor<Bytes>>;

/// calamine reads files made by anyone: a panic in it is an unreadable file, not the end of the
/// indexing thread.
fn guarded<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
        .unwrap_or_else(|_| Err(anyhow!("This Excel file can't be read: it is damaged, or of a kind Kairo doesn't know")))
}

fn why(e: XlsxError) -> anyhow::Error {
    match e {
        XlsxError::Password => anyhow!("This Excel file is protected with a password: Kairo can't open it"),
        e => anyhow!("This Excel file can't be read: {e}"),
    }
}

fn load(path: &Path) -> Result<Bytes> {
    let size = std::fs::metadata(path)?.len();
    if size > MAX_FILE_BYTES {
        bail!("This Excel file is larger than 512 MB: too large to show");
    }
    Ok(std::fs::read(path)?.into())
}

fn open(bytes: &Bytes, max_mb: u64) -> Result<Book> {
    // A file that is no zip (or a protected one) is calamine's to explain.
    if let Ok(mut zip) = ZipArchive::new(Cursor::new(bytes.clone())) {
        let mut unpacked = 0u64;
        for i in 0..zip.len() {
            unpacked = unpacked.saturating_add(zip.by_index_raw(i).map(|f| f.size()).unwrap_or(0));
        }
        if unpacked > max_mb * 1024 * 1024 {
            bail!("This Excel file unpacks to more than {max_mb} MB: too large to read");
        }
    }
    Xlsx::new(Cursor::new(bytes.clone())).map_err(why)
}

fn sheets_of(book: &Book) -> Vec<SheetInfo> {
    book.sheets_metadata()
        .iter()
        .filter(|s| s.typ == SheetType::WorkSheet)
        .map(|s| SheetInfo { name: s.name.clone(), hidden: s.visible != SheetVisible::Visible })
        .collect()
}

/// The workbook's sheets in their order; charts on sheets of their own are left out.
pub fn sheets(path: &Path) -> Result<Vec<SheetInfo>> {
    guarded(|| Ok(sheets_of(&open(&load(path)?, MAX_UNPACKED_MB)?)))
}

// ---------------------------------------------------------------------------
// Cells as text
// ---------------------------------------------------------------------------

/// A number as Excel keeps it: 15 significant digits, so 0.1 + 0.2 is 0.3.
fn number_text(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        return (v as i64).to_string();
    }
    let v: f64 = format!("{v:.14e}").parse().unwrap_or(v);
    if v.abs() >= 1e21 || v.abs() < 1e-7 { format!("{v:e}") } else { v.to_string() }
}

/// Hours, minutes and seconds; a duration may have more than 24 hours.
fn clock_text(days: f64) -> String {
    let s = (days.abs() * 86_400.0).round() as u64;
    format!("{}{:02}:{:02}:{:02}", if days < 0.0 && s > 0 { "-" } else { "" }, s / 3600, s / 60 % 60, s % 60)
}

fn date_text(d: &ExcelDateTime) -> String {
    let v = d.as_f64();
    // A time of day is a part of day 0.
    if d.is_duration() || (0.0..1.0).contains(&v) {
        return clock_text(v);
    }
    let (y, mo, da, h, mi, s, _) = d.to_ymd_hms_milli();
    match (h, mi, s) {
        (0, 0, 0) => format!("{y:04}-{mo:02}-{da:02}"),
        (_, _, 0) => format!("{y:04}-{mo:02}-{da:02} {h:02}:{mi:02}"),
        _ => format!("{y:04}-{mo:02}-{da:02} {h:02}:{mi:02}:{s:02}"),
    }
}

/// The workbook's number formats, each read once.
#[derive(Default)]
struct Formats {
    read: HashMap<usize, Option<NumberFormat>>,
    options: FormatOptions,
}

impl Formats {
    /// The number as its cell's format writes it, if that is not the plain number.
    fn apply(&mut self, v: f64, plain: &str, style: usize, styles: &[Style]) -> Option<String> {
        let format = self.read.entry(style).or_insert_with(|| {
            let code = &styles.get(style)?.number_format.as_ref()?.format_code;
            if code.is_empty() || code == "@" || code.eq_ignore_ascii_case("general") {
                return None;
            }
            NumberFormat::parse(code).ok()
        });
        let out = format.as_ref()?.format(v, &self.options);
        // Accounting formats pad with spaces. One that shows nothing (";;;") hides the number:
        // it is shown all the same.
        let out = out.trim();
        (!out.is_empty() && out != plain).then(|| out.to_string())
    }
}

/// A cell's plain value, and what Excel shows if that is something else; None for an empty cell.
fn cell_text(v: &DataRef, style: usize, styles: &[Style], formats: &mut Formats) -> Option<(String, Option<String>)> {
    let number = |v: f64, formats: &mut Formats| {
        let plain = number_text(v);
        let shown = formats.apply(v, &plain, style, styles);
        (plain, shown)
    };
    let text = match v {
        DataRef::Empty => return None,
        DataRef::Int(i) => return Some(number(*i as f64, formats)),
        DataRef::Float(f) => return Some(number(*f, formats)),
        DataRef::String(s) => s.clone(),
        DataRef::SharedString(s) => s.to_string(),
        DataRef::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_string(),
        DataRef::DateTime(d) => date_text(d),
        DataRef::DateTimeIso(s) => s.strip_suffix("T00:00:00").unwrap_or(s).to_string(),
        DataRef::DurationIso(s) => s.clone(),
        DataRef::Error(e) => e.to_string(),
    };
    (!text.is_empty()).then_some((text, None))
}

/// Call `each` with every cell that has a value: row and column from 0, value, shown text. Stops
/// when it returns false.
fn for_each_cell(book: &mut Book, sheet: &str, mut each: impl FnMut(u32, u32, String, Option<String>) -> bool) -> Result<()> {
    let mut cells = book.worksheet_cells_reader(sheet).map_err(why)?;
    let mut formats = Formats::default();
    while let Some((cell, style)) = cells.next_cell_with_style_id().map_err(why)? {
        let (r, c) = cell.get_position();
        if let Some((value, shown)) = cell_text(cell.get_value(), style, cells.styles(), &mut formats) {
            if !each(r, c, value, shown) {
                break;
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Hidden rows and columns
// ---------------------------------------------------------------------------

#[derive(Default)]
struct Hidden {
    /// From 0.
    rows: std::collections::HashSet<u32>,
    /// First and last, from 0.
    cols: Vec<(u32, u32)>,
    /// The sheet has formulas.
    formulas: bool,
}

fn attr(e: &BytesStart, name: &str) -> Option<String> {
    e.try_get_attribute(name).ok()?.map(|a| a.value.into_owned())
}

/// Read one part of the workbook, start tag by start tag, until `each` returns false.
fn for_each_tag(zip: &mut ZipArchive<Cursor<Bytes>>, part: &str, mut each: impl FnMut(&BytesStart) -> bool) -> Result<()> {
    // Part names ignore case.
    let name = zip.file_names().flatten().find(|n| n.eq_ignore_ascii_case(part)).map(|n| n.into_owned());
    let file = zip.by_name(&name.ok_or_else(|| anyhow!("no {part}"))?)?;
    let mut xml = quick_xml::Reader::from_reader(BufReader::new(file));
    xml.config_mut().check_end_names = false;
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match xml.read_event_into(&mut buf)? {
            Event::Start(e) | Event::Empty(e) => {
                if !each(&e) {
                    return Ok(());
                }
            }
            Event::Eof => return Ok(()),
            _ => {}
        }
    }
}

/// A part's name from a relationship's target: relative to `base`'s folder, or from the root.
fn resolve(base: &str, target: &str) -> String {
    let mut out: Vec<&str> = if target.starts_with('/') { Vec::new() } else { base.split('/').collect() };
    out.pop();
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => { out.pop(); }
            p => out.push(p),
        }
    }
    out.join("/")
}

/// The targets of a part's relationships whose id or type `wanted` accepts.
fn related(zip: &mut ZipArchive<Cursor<Bytes>>, base: &str, wanted: impl Fn(&str, &str) -> bool) -> Result<Option<String>> {
    let (dir, file) = base.rsplit_once('/').unwrap_or(("", base));
    let rels = format!("{dir}{}_rels/{file}.rels", if dir.is_empty() { "" } else { "/" });
    let mut found = None;
    for_each_tag(zip, &rels, |e| {
        if e.local_name().as_ref() == "Relationship"
            && wanted(&attr(e, "Id").unwrap_or_default(), &attr(e, "Type").unwrap_or_default())
        {
            found = attr(e, "Target").map(|t| resolve(base, &t));
        }
        found.is_none()
    })?;
    Ok(found)
}

/// What the sheet at `index` among the workbook's (charts included) hides.
fn read_hidden(bytes: &Bytes, index: usize) -> Result<Hidden> {
    let mut zip = ZipArchive::new(Cursor::new(bytes.clone()))?;
    let book = related(&mut zip, "", |_, kind| kind.ends_with("/officeDocument"))?.unwrap_or_else(|| "xl/workbook.xml".into());
    let mut at = 0;
    let mut id = None;
    for_each_tag(&mut zip, &book, |e| {
        if e.local_name().as_ref() == "sheet" {
            if at == index {
                // `r:id`, whatever the prefix; `sheetId` is another thing.
                id = e.attributes().with_checks(false).flatten()
                    .find(|a| a.key.as_ref().contains(':') && a.key.local_name().as_ref() == "id")
                    .map(|a| a.value.into_owned());
            }
            at += 1;
        }
        id.is_none()
    })?;
    let id = id.ok_or_else(|| anyhow!("no such sheet"))?;
    let part = related(&mut zip, &book, |i, _| i == id)?.ok_or_else(|| anyhow!("no such sheet"))?;
    let mut out = Hidden::default();
    let mut row = 0u32;
    for_each_tag(&mut zip, &part, |e| {
        let hidden = |e: &BytesStart| matches!(attr(e, "hidden").as_deref(), Some("1" | "true"));
        let number = |name: &str| attr(e, name).and_then(|v| v.parse::<u32>().ok());
        match e.local_name().as_ref() {
            "row" => {
                // Rows may leave their number out: then they count on from the one before.
                row = number("r").unwrap_or(row + 1);
                if hidden(e) && row <= MAX_ROWS {
                    out.rows.insert(row.saturating_sub(1));
                }
            }
            "col" if hidden(e) && out.cols.len() < MAX_COLS => {
                if let (Some(a), Some(b)) = (number("min"), number("max")) {
                    out.cols.push((a.saturating_sub(1), b.saturating_sub(1)));
                }
            }
            "f" => out.formulas = true,
            _ => {}
        }
        true
    })?;
    Ok(out)
}

// ---------------------------------------------------------------------------
// A sheet for the table
// ---------------------------------------------------------------------------

/// Put `v` at a place of a row that is only as long as it needs to be.
fn put<T: Default + Clone>(row: &mut Vec<T>, at: usize, v: T) {
    if row.len() <= at {
        row.resize(at + 1, T::default());
    }
    row[at] = v;
}

pub fn read_sheet(path: &Path, name: &str) -> Result<Sheet> {
    guarded(|| read_cells(&load(path)?, name, MAX_CELLS, MAX_SHEET_BYTES))
}

fn read_cells(bytes: &Bytes, name: &str, max_cells: usize, max_bytes: usize) -> Result<Sheet> {
    let mut book = open(bytes, MAX_UNPACKED_MB)?;
    let index = book.sheets_metadata().iter().position(|s| s.name == name)
        .ok_or_else(|| anyhow!("The sheet “{name}” is no longer in this file"))?;

    let mut out = Sheet::default();
    let mut shown: Vec<Vec<Option<String>>> = Vec::new();
    let mut any_shown = false;
    let (read, hidden) = rayon::join(
        || {
            // Rows by number; they come in order in every file Excel wrote, but need not.
            let mut at: HashMap<u32, usize> = HashMap::new();
            let (mut count, mut size) = (0usize, 0usize);
            let done = for_each_cell(&mut book, name, |r, c, value, text| {
                let k = *at.entry(r).or_insert_with(|| {
                    out.rows.push(Vec::new());
                    out.numbers.push(r + 1);
                    shown.push(Vec::new());
                    out.rows.len() - 1
                });
                // The empty cells before one count too: they take their room.
                count += (c as usize + 1).saturating_sub(out.rows[k].len());
                size += value.len() + text.as_ref().map_or(0, String::len);
                if count > max_cells || size > max_bytes {
                    out.truncated = true;
                    return false;
                }
                put(&mut out.rows[k], c as usize, value);
                if text.is_some() {
                    any_shown = true;
                    put(&mut shown[k], c as usize, text);
                }
                true
            });
            done.map(|_| at)
        },
        // Without it, nothing is hidden: the values are what matters.
        || read_hidden(bytes, index).unwrap_or(Hidden { formulas: true, ..Hidden::default() }),
    );
    let mut at = read?;

    if hidden.formulas {
        let mut cells = book.worksheet_cells_reader(name).map_err(why)?;
        let mut formulas: Vec<Vec<Option<String>>> = vec![Vec::new(); out.rows.len()];
        let mut any = false;
        let (mut count, mut size) = (0usize, 0usize);
        while let Some(cell) = cells.next_formula().map_err(why)? {
            let (r, c) = cell.get_position();
            let text = cell.get_value();
            if text.is_empty() {
                continue;
            }
            // A formula in a row that has no value anywhere: the row is there all the same.
            if !at.contains_key(&r) {
                if out.truncated {
                    continue;
                }
                at.insert(r, out.rows.len());
                out.rows.push(Vec::new());
                out.numbers.push(r + 1);
                shown.push(Vec::new());
                formulas.push(Vec::new());
            }
            let (k, c) = (at[&r], c as usize);
            let formula = format!("={text}");
            // Never calculated (written by a program, not by Excel): its text stands for the result.
            let stands = out.rows[k].get(c).is_none_or(String::is_empty) && !out.truncated;
            // Counted as the values were.
            count += (c + 1).saturating_sub(formulas[k].len().min(if stands { out.rows[k].len() } else { usize::MAX }));
            size += formula.len() * if stands { 2 } else { 1 };
            if count > max_cells || size > max_bytes {
                out.truncated = true;
                break;
            }
            if stands {
                put(&mut out.rows[k], c, formula.clone());
            }
            put(&mut formulas[k], c, Some(formula));
            any = true;
        }
        if any {
            out.formulas = formulas;
        }
    }
    if any_shown {
        out.shown = shown;
    }

    // In the sheet's order, whatever the file's.
    if !out.numbers.is_sorted() {
        let mut order: Vec<usize> = (0..out.numbers.len()).collect();
        order.sort_by_key(|&i| out.numbers[i]);
        fn pick<T: Default>(v: &mut [T], order: &[usize]) -> Vec<T> {
            if v.is_empty() { Vec::new() } else { order.iter().map(|&i| std::mem::take(&mut v[i])).collect() }
        }
        out.rows = pick(&mut out.rows, &order);
        out.shown = pick(&mut out.shown, &order);
        out.formulas = pick(&mut out.formulas, &order);
        out.numbers = order.iter().map(|&i| out.numbers[i]).collect();
    }

    let first = out.rows.iter().filter_map(|r| r.iter().position(|v| !v.is_empty())).min().unwrap_or(0);
    if first > 0 {
        out.first_col = first;
        out.rows.iter_mut().for_each(|r| drop(r.drain(..first.min(r.len()))));
        for part in [&mut out.shown, &mut out.formulas] {
            part.iter_mut().for_each(|r| drop(r.drain(..first.min(r.len()))));
        }
    }
    let width = out.rows.iter().map(Vec::len).max().unwrap_or(0);
    out.hidden_rows = (0..out.numbers.len()).filter(|&i| hidden.rows.contains(&(out.numbers[i] - 1))).collect();
    out.hidden_cols = (0..width.min(MAX_COLS))
        .filter(|c| hidden.cols.iter().any(|&(a, b)| (a as usize..=b as usize).contains(&(c + first))))
        .collect();
    Ok(out)
}

// ---------------------------------------------------------------------------
// The workbook as text, for the index
// ---------------------------------------------------------------------------

/// The workbook as lines: each sheet's name, then its rows, the cells as shown and tab-separated.
/// `each` gets the sheet, the row's number in Excel (None for the name) and the line, and stops
/// it by returning false. The index's text and `place` both come from here, so that a line of one
/// is the same line of the other. A row longer than the index's whole text ends it there.
fn for_each_line(bytes: &Bytes, mut each: impl FnMut(&str, Option<u32>, &str) -> bool) -> Result<()> {
    let mut book = open(bytes, MAX_INDEXED_MB)?;
    for sheet in sheets_of(&book) {
        if !each(&sheet.name, None, &sheet.name.replace(['\n', '\r'], " ")) {
            return Ok(());
        }
        let mut line = String::new();
        let mut row = None;
        let mut on = true;
        let read = for_each_cell(&mut book, &sheet.name, |r, _, value, shown| {
            if row != Some(r) {
                if let Some(done) = row {
                    on = each(&sheet.name, Some(done + 1), &line);
                }
                row = Some(r);
                line.clear();
            } else {
                line.push('\t');
            }
            let text = shown.unwrap_or(value);
            if line.len() + text.len() > MAX_INDEX_BYTES {
                on = false;
            }
            if !on {
                return false;
            }
            line.extend(text.chars().map(|c| if matches!(c, '\n' | '\r' | '\t') { ' ' } else { c }));
            on
        });
        if let (true, Some(last)) = (on, row) {
            on = each(&sheet.name, Some(last + 1), &line);
        }
        if !on {
            return Ok(());
        }
        // One sheet that can't be read doesn't hide the others.
        if let Err(e) = read {
            crate::say_err!("workbook: sheet {}: {e}", sheet.name);
        }
    }
    Ok(())
}

/// The text the index keeps, its first `max` bytes.
pub fn index_text(path: &Path, max: usize) -> Result<String> {
    guarded(|| {
        let mut out = String::new();
        for_each_line(&load(path)?, |_, _, line| {
            if out.len() + line.len() + 1 > max {
                return false;
            }
            out.push_str(line);
            out.push('\n');
            true
        })?;
        Ok(out)
    })
}

/// Where a line (from 1) of the index's text is: the sheet, and the row's number in Excel (None
/// for the line of the sheet's name).
pub fn place(path: &Path, line: u32) -> Result<Option<(String, Option<u32>)>> {
    guarded(|| {
        let mut at = 0u32;
        let mut found = None;
        for_each_line(&load(path)?, |sheet, row, _| {
            at += 1;
            if at == line {
                found = Some((sheet.to_string(), row));
            }
            at < line
        })?;
        Ok(found)
    })
}

#[cfg(test)]
#[path = "workbook_tests.rs"]
mod tests;
