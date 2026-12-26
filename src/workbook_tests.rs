use super::*;
use std::io::Write;

const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";

/// A workbook of these sheets: name, attributes of its <sheet>, and what its <worksheet> holds.
fn workbook(sheets: &[(&str, &str, &str)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let mut add = |name: &str, text: String| {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    };
    let rels = |inner: String| format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{inner}</Relationships>");
    add("_rels/.rels", rels(format!("<Relationship Id=\"a\" Type=\"{REL}/officeDocument\" Target=\"xl/workbook.xml\"/>")));
    let list: String = sheets.iter().enumerate()
        .map(|(i, (name, attrs, _))| format!("<sheet name=\"{name}\" sheetId=\"{}\" {attrs} r:id=\"s{i}\"/>", i + 1)).collect();
    add("xl/workbook.xml", format!("<workbook xmlns=\"{MAIN}\" xmlns:r=\"{REL}\"><sheets>{list}</sheets></workbook>"));
    let parts: String = (0..sheets.len())
        .map(|i| format!("<Relationship Id=\"s{i}\" Type=\"{REL}/worksheet\" Target=\"worksheets/sheet{i}.xml\"/>")).collect();
    add("xl/_rels/workbook.xml.rels", rels(format!("{parts}<Relationship Id=\"st\" Type=\"{REL}/styles\" Target=\"styles.xml\"/>")));
    // Styles 1 to 7: a date, thousands, percent, leading zeros, date and time, a time, more than 24 hours.
    add("xl/styles.xml", format!(
        "<styleSheet xmlns=\"{MAIN}\"><numFmts count=\"2\"><numFmt numFmtId=\"164\" formatCode=\"00000\"/><numFmt numFmtId=\"165\" formatCode=\"_(&quot;€&quot;* #,##0.00_)\"/></numFmts>\
         <cellXfs count=\"9\"><xf numFmtId=\"0\"/><xf numFmtId=\"14\"/><xf numFmtId=\"4\"/><xf numFmtId=\"9\"/><xf numFmtId=\"164\"/>\
         <xf numFmtId=\"22\"/><xf numFmtId=\"20\"/><xf numFmtId=\"46\"/><xf numFmtId=\"165\"/></cellXfs></styleSheet>"));
    for (i, (_, _, inner)) in sheets.iter().enumerate() {
        add(&format!("xl/worksheets/sheet{i}.xml"), format!("<worksheet xmlns=\"{MAIN}\">{inner}</worksheet>"));
    }
    zip.finish().unwrap().into_inner()
}
fn text(at: &str, v: &str) -> String {
    format!("<c r=\"{at}\" t=\"inlineStr\"><is><t>{v}</t></is></c>")
}
fn read(book: Vec<u8>, sheet: &str) -> Sheet {
    read_cells(&book.into(), sheet, MAX_CELLS, MAX_SHEET_BYTES).unwrap()
}
fn saved(book: Vec<u8>) -> tempfile::NamedTempFile {
    let mut f = tempfile::Builder::new().suffix(".xlsx").tempfile().unwrap();
    f.write_all(&book).unwrap();
    f
}
fn some(v: &[&str]) -> Vec<Option<String>> {
    v.iter().map(|s| (!s.is_empty()).then(|| s.to_string())).collect()
}

#[test]
fn numbers_keep_their_value_beside_what_excel_shows() {
    let s = read(workbook(&[("A", "", "<sheetData><row r=\"1\">\
        <c r=\"A1\"><v>1234.5</v></c><c r=\"B1\" s=\"2\"><v>1234.5</v></c><c r=\"C1\" s=\"3\"><v>0.25</v></c>\
        <c r=\"D1\" s=\"4\"><v>42</v></c><c r=\"E1\" s=\"8\"><v>1234.5</v></c><c r=\"F1\"><v>0.30000000000000004</v></c>\
        <c r=\"G1\" t=\"b\"><v>1</v></c><c r=\"H1\" t=\"e\"><v>#N/A</v></c></row></sheetData>")]), "A");
    assert_eq!(s.rows, [["1234.5", "1234.5", "0.25", "42", "1234.5", "0.3", "TRUE", "#N/A"]]);
    assert_eq!(s.shown[0][..4], some(&["", "1,234.50", "25%", "00042"]));
    let euro = s.shown[0][4].clone().unwrap();
    assert!(euro.starts_with('€') && euro.ends_with("1,234.50"), "{euro}");
}

#[test]
fn dates_and_times_are_iso() {
    let s = read(workbook(&[("A", "", "<sheetData><row r=\"1\">\
        <c r=\"A1\" s=\"1\"><v>46381</v></c><c r=\"B1\" s=\"5\"><v>46381.604166666664</v></c><c r=\"C1\" s=\"6\"><v>0.5</v></c>\
        <c r=\"D1\" s=\"7\"><v>1.25</v></c></row></sheetData>")]), "A");
    assert_eq!(s.rows, [["2026-12-25", "2026-12-25 14:30", "12:00:00", "30:00:00"]]);
    assert!(s.shown.is_empty());
}

#[test]
fn rows_and_columns_start_where_the_sheet_does() {
    let s = read(workbook(&[("A", "", &format!("<sheetData><row r=\"3\">{}</row><row r=\"4\"/><row r=\"7\">{}{}</row></sheetData>",
        text("C3", "a"), text("B7", "b"), text("D7", "d")))]), "A");
    assert_eq!((s.first_col, &s.numbers[..]), (1, &[3, 7][..]));
    assert_eq!(s.rows, [vec!["", "a"], vec!["b", "", "d"]]);
}

#[test]
fn hidden_rows_columns_and_sheets() {
    let book = workbook(&[
        ("Seen", "", &format!("<cols><col min=\"3\" max=\"3\" hidden=\"1\"/><col min=\"5\" max=\"16384\" hidden=\"1\"/></cols><sheetData>\
            <row r=\"2\">{}{}</row><row r=\"3\" hidden=\"1\">{}</row><row r=\"9\" hidden=\"1\"/></sheetData>",
            text("B2", "x"), text("C2", "y"), text("B3", "z"))),
        ("Hid", "state=\"hidden\"", "<sheetData/>"),
        ("Very", "state=\"veryHidden\"", "<sheetData/>"),
    ]);
    let f = saved(book.clone());
    let list: Vec<_> = sheets(f.path()).unwrap().into_iter().map(|s| (s.name, s.hidden)).collect();
    assert_eq!(list, [("Seen".to_string(), false), ("Hid".into(), true), ("Very".into(), true)]);
    let s = read(book.clone(), "Seen");
    assert_eq!((s.hidden_rows, s.hidden_cols), (vec![1], vec![1]));
    assert!(read(book, "Hid").rows.is_empty());
}

#[test]
fn formulas_show_their_result_or_themselves() {
    let s = read(workbook(&[("A", "", "<sheetData>\
        <row r=\"1\"><c r=\"A1\"><v>2</v></c><c r=\"B1\"><f>A1*2</f><v>4</v></c></row>\
        <row r=\"2\"><c r=\"A2\"><v>3</v></c><c r=\"B2\"><f>SUM(A1:A2)</f></c></row>\
        <row r=\"5\"><c r=\"A5\"><f>NOW()</f></c></row></sheetData>")]), "A");
    assert_eq!(s.rows, [vec!["2", "4"], vec!["3", "=SUM(A1:A2)"], vec!["=NOW()"]]);
    assert_eq!(s.formulas, [some(&["", "=A1*2"]), some(&["", "=SUM(A1:A2)"]), some(&["=NOW()"])]);
    assert_eq!(s.numbers, [1, 2, 5]);
}

#[test]
fn a_sheet_too_large_is_cut_and_says_so() {
    let rows: String = (1..=10).map(|r| format!("<row r=\"{r}\"><c r=\"A{r}\"><v>{r}</v></c><c r=\"B{r}\"><v>{r}</v></c></row>")).collect();
    let s = read_cells(&workbook(&[("A", "", &format!("<sheetData>{rows}</sheetData>"))]).into(), "A", 6, MAX_SHEET_BYTES).unwrap();
    assert!(s.truncated);
    assert_eq!(s.rows.iter().map(Vec::len).sum::<usize>(), 6);
}

#[test]
fn a_sheet_with_too_much_text_is_cut_and_says_so() {
    let long = "x".repeat(100);
    let rows: String = (1..=10).map(|r| format!("<row r=\"{r}\">{}</row>", text(&format!("A{r}"), &long))).collect();
    let s = read_cells(&workbook(&[("A", "", &format!("<sheetData>{rows}</sheetData>"))]).into(), "A", MAX_CELLS, 450).unwrap();
    assert!(s.truncated);
    assert_eq!(s.rows.iter().flatten().filter(|v| !v.is_empty()).count(), 4);
}

#[test]
fn formulas_far_to_the_right_count_with_the_room_before_them() {
    let rows: String = (1..=10).map(|r| format!("<row r=\"{r}\"><c r=\"A{r}\"><v>1</v></c><c r=\"XFD{r}\"><f>A1</f></c></row>")).collect();
    let book: Bytes = workbook(&[("A", "", &format!("<sheetData>{rows}</sheetData>"))]).into();
    let s = read_cells(&book, "A", 40_000, MAX_SHEET_BYTES).unwrap();
    assert!(s.truncated);
    assert_eq!(s.formulas.iter().filter(|r| !r.is_empty()).count(), 2);
    let s = read_cells(&book, "A", MAX_CELLS, 25).unwrap();
    assert!(s.truncated && s.formulas.iter().filter(|r| !r.is_empty()).count() < 10);
    assert!(!read_cells(&book, "A", MAX_CELLS, MAX_SHEET_BYTES).unwrap().truncated);
}

#[test]
fn a_row_longer_than_the_index_ends_its_text() {
    let long = "x".repeat(MAX_INDEX_BYTES / 2);
    let f = saved(workbook(&[
        ("A", "", &format!("<sheetData><row r=\"1\">{}</row><row r=\"2\">{}{}{}</row></sheetData>", text("A1", "a"), text("A2", &long), text("B2", &long), text("C2", &long))),
        ("B", "", "<sheetData/>"),
    ]));
    assert_eq!(index_text(f.path(), usize::MAX).unwrap(), "A\na\n");
    assert_eq!(place(f.path(), 3).unwrap(), None);
}

#[test]
fn a_file_that_unpacks_to_too_much_is_refused() {
    let book: Bytes = workbook(&[("A", "", &format!("<sheetData><row r=\"1\">{}</row></sheetData>", text("A1", &"x".repeat(2 * 1024 * 1024))))]).into();
    assert!(open(&book, 1).err().unwrap().to_string().contains("more than 1 MB"));
    assert!(open(&book, 3).is_ok());
}

#[test]
fn the_index_text_and_its_places_agree() {
    let f = saved(workbook(&[
        ("Costs", "", &format!("<sheetData><row r=\"1\">{}{}</row><row r=\"4\"><c r=\"A4\" s=\"2\"><v>1234.5</v></c></row></sheetData>",
            text("A1", "two\nlines"), text("C1", "tab"))),
        ("Notes", "state=\"hidden\"", &format!("<sheetData><row r=\"8\">{}</row></sheetData>", text("A8", "needle"))),
    ]));
    let t = index_text(f.path(), MAX_INDEX_BYTES).unwrap();
    assert_eq!(t, "Costs\ntwo lines\ttab\n1,234.50\nNotes\nneedle\n");
    let at = |line| place(f.path(), line).unwrap();
    assert_eq!(at(1), Some(("Costs".into(), None)));
    assert_eq!(at(3), Some(("Costs".into(), Some(4))));
    assert_eq!(at(5), Some(("Notes".into(), Some(8))));
    assert_eq!(at(6), None);
    assert_eq!(index_text(f.path(), 19).unwrap(), "Costs\n");
}

#[test]
fn its_text_is_searched_and_a_lock_file_is_not() {
    let dir = tempfile::TempDir::new().unwrap();
    let book = workbook(&[("Costs", "", &format!("<sheetData><row r=\"2\">{}</row></sheetData>", text("A2", "haystackneedle")))]);
    for name in ["costs.xlsx", "~$costs.xlsx"] { std::fs::write(dir.path().join(name), &book).unwrap(); }
    std::fs::write(dir.path().join("broken.xlsx"), b"no zip").unwrap();
    let db = tempfile::NamedTempFile::new().unwrap();
    let mut conn = crate::db::open(db.path()).unwrap();
    let cfg = crate::config::IndexConfig::default();
    crate::indexer::index_folder(&mut conn, dir.path(), &cfg).unwrap();
    let files: u64 = conn.query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0)).unwrap();
    assert_eq!(files, 2, "the damaged one is listed by its name, the lock file is not");
    let hits = crate::search::search(&conn, "haystackneedle", &cfg).unwrap();
    assert_eq!(hits.len(), 1);
}

#[test]
fn what_is_no_workbook_says_why() {
    let why = |b: &[u8]| sheets(saved(b.to_vec()).path()).unwrap_err().to_string();
    assert!(why(b"not a zip at all").contains("can't be read"), "{}", why(b"not a zip at all"));
    assert!(read_cells(&workbook(&[("A", "", "<sheetData/>")]).into(), "B", 1, MAX_SHEET_BYTES).unwrap_err().to_string().contains("no longer"));
    assert!(is_workbook(Path::new("/x/Costs.XLSX")) && is_workbook(Path::new("a.xlsm")) && !is_workbook(Path::new("a.xls")));
    assert!(is_lock_file("~$Costs.xlsx"));
}
