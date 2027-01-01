//! Minimal RFC 4180 CSV reader (quoted fields, doubled quotes, CRLF, newlines inside quotes).
pub fn parse(text: &str) -> Vec<Vec<String>> {
    let mut rows = vec![];
    let mut row = vec![];
    let mut f = String::new();
    let mut q = false;
    let mut it = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = it.next() {
        match (q, c) {
            (true, '"') if it.peek() == Some(&'"') => {
                f.push('"');
                it.next();
            }
            (true, '"') => q = false,
            (true, x) => f.push(x),
            (false, '"') => q = true,
            (false, ',') => row.push(std::mem::take(&mut f)),
            (false, '\r') => {}
            (false, '\n') => {
                row.push(std::mem::take(&mut f));
                rows.push(std::mem::take(&mut row));
            }
            (false, x) => f.push(x),
        }
    }
    if !f.is_empty() || !row.is_empty() {
        row.push(f);
        rows.push(row);
    }
    rows.retain(|r| !(r.len() == 1 && r[0].trim().is_empty()));
    rows
}

/// Rows as (header -> value) maps, with the 1-based data row number.
pub fn records(text: &str) -> Vec<(usize, std::collections::BTreeMap<String, String>)> {
    let mut rows = parse(text).into_iter();
    let Some(head) = rows.next() else { return vec![] };
    rows.enumerate()
        .map(|(i, r)| {
            (i + 1, head.iter().cloned().zip(r.into_iter().chain(std::iter::repeat(String::new()))).collect())
        })
        .collect()
}
