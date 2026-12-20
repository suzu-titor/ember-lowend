//! Strict, bounded importer for legacy PresentMon CSV (`MsBetweenPresents`).
//!
//! Scope (docs/EMBER_ENGINEERING.md sections 6-7): one documented schema, one
//! PID and swap chain per run chosen explicitly by the capture record, and a
//! precise diagnostic for anything else. Nothing is coerced: a bad interval is
//! an error naming its line, never a zero.
//!
//! Required columns (exact, case-sensitive, no duplicates): `ProcessID`,
//! `SwapChainAddress`, `MsBetweenPresents`. Optional: `Dropped` (`0` or `1`).
//! Extra columns are ignored. A UTF-8 BOM, CRLF and quoted fields are accepted.
//!
//! Semantics worth knowing:
//! * Intervals are application presentation cadence. Dropped presents stay in
//!   the series (they are still presents); they are only counted.
//! * Legacy PresentMon writes `0` for the first present of a swap chain because
//!   it has no predecessor. That one leading zero is excluded and counted in
//!   `excluded`. A zero anywhere else is an error.
//! * Swap-chain addresses are compared as hex numbers when both sides are
//!   `0x` hex (so `0x1` equals `0x0000000000000001`), otherwise as exact text.

use crate::Capture;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{self, Read};

pub const SUPPORTED_SOURCE: &str = "presentmon-csv";
pub const SUPPORTED_METRIC: &str = "MsBetweenPresents";

/// Hard bounds. Input beyond any of them is rejected, never truncated.
pub const MAX_INPUT_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_LINE_BYTES: usize = 64 * 1024;
pub const MAX_ROWS: usize = 10_000_000;
/// Distinct (pid, swap chain) pairs remembered for the selection diagnostic.
const MAX_CANDIDATES: usize = 64;
/// Candidates listed in a "no rows matched" message.
const SHOWN_CANDIDATES: usize = 8;

/// A parsed selection of one process and swap chain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Trace {
    /// Valid intervals in milliseconds, capture order.
    pub intervals: Vec<f64>,
    #[serde(default)]
    pub fixture_application: bool,
    /// Selected rows left out of `intervals` (the predecessor-less first row).
    pub excluded: usize,
    /// Selected rows flagged `Dropped = 1`; `None` when the column is absent.
    pub dropped: Option<usize>,
    /// Rows that matched the selected PID and swap chain.
    pub selected_rows: usize,
    /// Rows belonging to other processes or swap chains (not analysed).
    pub other_rows: usize,
    /// Plain-language limits of this series, to carry into reports.
    pub limitations: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Limits {
    pub max_bytes: u64,
    pub max_line: usize,
    pub max_rows: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_bytes: MAX_INPUT_BYTES,
            max_line: MAX_LINE_BYTES,
            max_rows: MAX_ROWS,
        }
    }
}

/// Read adapter enforcing a total-size and a line-length ceiling, so one
/// hostile record cannot make the CSV parser buffer unbounded memory.
#[derive(Clone, Copy, PartialEq)]
enum Field {
    Start,
    Plain,
    Quoted,
    Closed,
}

struct Bounded<R> {
    field: Field,
    record: usize,
    row: usize,
    inner: R,
    total: u64,
    line: usize,
    limits: Limits,
}

impl<R: Read> Read for Bounded<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.total += n as u64;
        if self.total > self.limits.max_bytes {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("input exceeds the {} byte limit", self.limits.max_bytes),
            ));
        }
        use Field::*;
        if n == 0 && self.field == Quoted && !buf.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("unterminated quote in record {}", self.row),
            ));
        }
        for (i, &b) in buf[..n].iter().enumerate() {
            let offset = self.total - n as u64 + i as u64;
            if offset < 3 && b == [0xef, 0xbb, 0xbf][offset as usize] {
                continue;
            }
            self.record += 1;
            self.field = match (self.field, b) {
                (Start | Closed, b'"') => Quoted,
                (Quoted, b'"') => Closed,
                (Quoted, _) => Quoted,
                (_, b',') => Start,
                (_, b'\r' | b'\n') => {
                    if self.record > 1 {
                        self.row += 1;
                    }
                    self.record = 0;
                    Start
                }
                (Plain, b'"') | (Closed, _) => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("invalid quoting in record {}", self.row),
                    ));
                }
                _ => Plain,
            };
            if self.record > MAX_LINE_BYTES * 4 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "record exceeds 256 KiB",
                ));
            }
            if b == b'\n' || b == b'\r' {
                self.line = 0;
            } else {
                self.line += 1;
                if self.line > self.limits.max_line {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("a line exceeds the {} byte limit", self.limits.max_line),
                    ));
                }
            }
        }
        Ok(n)
    }
}

/// Parse a PresentMon CSV and return the intervals of the capture's selected
/// process and swap chain.
pub fn parse(reader: impl Read, capture: &Capture) -> Result<Trace, String> {
    parse_with_limits(reader, capture, Limits::default())
}

pub(crate) fn parse_with_limits(
    reader: impl Read,
    capture: &Capture,
    limits: Limits,
) -> Result<Trace, String> {
    check_capture(capture)?;
    let want_chain = normalize_chain(&capture.swap_chain);

    let mut rdr = csv::ReaderBuilder::new()
        .has_headers(true)
        .flexible(false)
        .from_reader(Bounded {
            inner: reader,
            field: Field::Start,
            record: 0,
            row: 1,
            total: 0,
            line: 0,
            limits,
        });

    // ---- header ----
    let header = rdr
        .byte_headers()
        .map_err(|e| format!("malformed CSV header: {e}"))?
        .clone();
    if header.is_empty() || (header.len() == 1 && header[0].is_empty()) {
        return Err("empty input: no CSV header found".to_string());
    }
    let mut columns: BTreeMap<String, usize> = BTreeMap::new();
    for (i, raw) in header.iter().enumerate() {
        let raw = if i == 0 {
            raw.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(raw)
        } else {
            raw
        };
        let name = std::str::from_utf8(raw)
            .map_err(|_| format!("header column {} is not valid UTF-8", i + 1))?
            .to_string();
        if columns.insert(name.clone(), i).is_some() {
            return Err(format!("duplicate header column `{name}`"));
        }
    }
    let col_ms = *columns.get(SUPPORTED_METRIC).ok_or_else(|| {
        let hint = if columns.contains_key("FrameTime") {
            " (this looks like a newer PresentMon schema with FrameTime, which is unsupported)"
        } else {
            " (summary files and other schemas without raw per-frame timings are unsupported)"
        };
        format!("missing required column `{SUPPORTED_METRIC}`{hint}")
    })?;
    let col_pid = *columns
        .get("ProcessID")
        .ok_or("missing required column `ProcessID`")?;
    let col_chain = *columns
        .get("SwapChainAddress")
        .ok_or("missing required column `SwapChainAddress`")?;
    let col_dropped = columns.get("Dropped").copied();

    // ---- rows ----
    let mut intervals: Vec<f64> = Vec::new();
    let mut fixture_application = false;
    let application = columns.get("Application").copied();
    let mut excluded = 0usize;
    let mut dropped = col_dropped.map(|_| 0usize);
    let mut selected_rows = 0usize;
    let mut other_rows = 0usize;
    let mut rows = 0usize;
    let mut others: BTreeMap<(u32, String), usize> = BTreeMap::new();
    let mut rec = csv::ByteRecord::new();

    loop {
        match rdr.read_byte_record(&mut rec) {
            Ok(true) => {}
            Ok(false) => break,
            Err(e) => return Err(format!("malformed CSV: {e}")),
        }
        rows += 1;
        if rows > limits.max_rows {
            return Err(format!("more than {} data rows", limits.max_rows));
        }
        let line = rec.position().map_or(0, |p| p.line());

        let pid_text = text(&rec, col_pid, "ProcessID", line)?;
        let pid: u32 = pid_text
            .parse()
            .map_err(|_| format!("line {line}: invalid ProcessID `{pid_text}`"))?;
        let chain = normalize_chain(text(&rec, col_chain, "SwapChainAddress", line)?);

        if pid != capture.pid || chain != want_chain {
            other_rows += 1;
            if others.len() < MAX_CANDIDATES || others.contains_key(&(pid, chain.clone())) {
                *others.entry((pid, chain)).or_insert(0) += 1;
            }
            continue;
        }

        selected_rows += 1;
        fixture_application |=
            application.is_some_and(|col| rec[col].eq_ignore_ascii_case(b"fixture.exe"));
        if let (Some(c), Some(d)) = (col_dropped, dropped.as_mut()) {
            match text(&rec, c, "Dropped", line)? {
                "0" => {}
                "1" => *d += 1,
                other => {
                    return Err(format!(
                        "line {line}: invalid Dropped `{other}` (expected 0 or 1)"
                    ));
                }
            }
        }

        let value = parse_interval(text(&rec, col_ms, SUPPORTED_METRIC, line)?)
            .map_err(|why| format!("line {line}: invalid {SUPPORTED_METRIC}: {why}"))?;
        if value == 0.0 && selected_rows == 1 {
            excluded += 1; // first present: no predecessor
            continue;
        }
        if value <= 0.0 {
            return Err(format!(
                "line {line}: invalid {SUPPORTED_METRIC}: must be strictly positive ({value})"
            ));
        }
        intervals.push(value);
    }

    if rows == 0 {
        return Err("no data rows after the header".to_string());
    }
    if selected_rows == 0 {
        let mut msg = format!(
            "no rows match pid {} and swap chain {}",
            capture.pid, capture.swap_chain
        );
        if others.is_empty() {
            msg.push_str("; the file has no analysable rows");
        } else {
            msg.push_str("; candidates in the file (pid, swap chain, rows): ");
            let mut ranked: Vec<_> = others.iter().collect();
            ranked.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
            let list: Vec<String> = ranked
                .iter()
                .take(SHOWN_CANDIDATES)
                .map(|((p, c), n)| format!("({p}, {c}, {n})"))
                .collect();
            msg.push_str(&list.join(", "));
            if ranked.len() > SHOWN_CANDIDATES {
                msg.push_str(", ...");
            }
            msg.push_str(". Select one explicitly in the capture record");
        }
        return Err(msg);
    }
    if intervals.is_empty() {
        return Err(format!(
            "no valid intervals: the {selected_rows} selected row(s) held only a predecessor-less first present"
        ));
    }

    Ok(Trace {
        fixture_application,
        intervals,
        excluded,
        dropped,
        selected_rows,
        other_rows,
        limitations: limitations(excluded, dropped, other_rows),
    })
}

pub(crate) fn limitations(
    excluded: usize,
    dropped: Option<usize>,
    other_rows: usize,
) -> Vec<String> {
    let mut limitations = vec![
        "intervals are application presentation cadence (MsBetweenPresents), not display or internal frame times".to_string(),
    ];
    if excluded > 0 {
        limitations.push(format!(
            "the first present of the swap chain has no predecessor (interval 0); {excluded} row excluded"
        ));
    }
    if dropped.is_none() {
        limitations.push("no Dropped column: dropped-frame information is unavailable".to_string());
    } else {
        limitations.push("dropped presents are kept in the series and only counted".to_string());
    }
    if other_rows > 0 {
        limitations.push(format!(
            "{other_rows} row(s) from other processes or swap chains were not analysed"
        ));
    }

    limitations
}

fn check_capture(c: &Capture) -> Result<(), String> {
    if c.source != SUPPORTED_SOURCE {
        return Err(format!(
            "unsupported capture source `{}` (only `{SUPPORTED_SOURCE}`)",
            c.source
        ));
    }
    if c.metric != SUPPORTED_METRIC {
        return Err(format!(
            "unsupported capture metric `{}` (only `{SUPPORTED_METRIC}`)",
            c.metric
        ));
    }
    if c.swap_chain.trim().is_empty() {
        return Err("capture record has no swap_chain selection".to_string());
    }
    Ok(())
}

fn text<'a>(
    rec: &'a csv::ByteRecord,
    col: usize,
    name: &str,
    line: u64,
) -> Result<&'a str, String> {
    let raw = rec
        .get(col)
        .ok_or_else(|| format!("line {line}: missing field `{name}`"))?;
    std::str::from_utf8(raw).map_err(|_| format!("line {line}: `{name}` is not valid UTF-8"))
}

/// `0x0000AB` and `0xab` become `0xab`; anything that is not `0x` hex is kept.
fn normalize_chain(s: &str) -> String {
    let s = s.trim();
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X"))
        && !hex.is_empty()
        && hex.len() <= 16
        && hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        let t = hex.trim_start_matches('0');
        return format!(
            "0x{}",
            if t.is_empty() { "0" } else { t }.to_ascii_lowercase()
        );
    }
    s.to_string()
}

/// Decimal milliseconds. Only digits, `.`, signs and exponent letters are
/// allowed, so `NaN`, `inf` and hex never reach the float parser.
fn parse_interval(s: &str) -> Result<f64, String> {
    if s.is_empty() {
        return Err("empty value".to_string());
    }
    if !s
        .bytes()
        .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'+' | b'e' | b'E'))
    {
        return Err(format!(
            "`{}` is not a number",
            s.chars().take(32).collect::<String>()
        ));
    }
    let v: f64 = s.parse().map_err(|_| {
        format!(
            "`{}` is not a number",
            s.chars().take(32).collect::<String>()
        )
    })?;
    if !v.is_finite() {
        return Err("not finite".to_string());
    }
    if v == 0.0
        && s.split(['e', 'E'])
            .next()
            .unwrap_or_default()
            .contains(['1', '2', '3', '4', '5', '6', '7', '8', '9'])
    {
        return Err("underflow".into());
    }
    if v.is_sign_negative() {
        return Err(format!("negative ({v})"));
    }
    if v != 0.0 && !(1e-6..=86_400_000.0).contains(&v) {
        return Err("outside 1 ns to 24 h".into());
    }
    Ok(v)
}

#[test]
fn rejects_bad_quotes_and_extreme_values() {
    for ms in ["\"5", "5\"", "\"5\"x", "1e-999", "1e-310", "1e300", "-0"] {
        let input = format!("ProcessID,SwapChainAddress,MsBetweenPresents\n1,0x1,{ms}\n1,0x1,30");
        let capture = Capture {
            source: SUPPORTED_SOURCE.into(),
            version: "1".into(),
            metric: SUPPORTED_METRIC.into(),
            pid: 1,
            swap_chain: "0x1".into(),
            window: "all".into(),
        };
        assert!(parse(input.as_bytes(), &capture).is_err(), "{ms}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HDR: &str = "Application,ProcessID,SwapChainAddress,Runtime,SyncInterval,PresentFlags,AllowsTearing,PresentMode,Dropped,TimeInSeconds,MsBetweenPresents,MsBetweenDisplayChange,MsInPresentAPI";

    fn cap(pid: u32, chain: &str) -> Capture {
        Capture {
            source: "presentmon-csv".into(),
            version: "1.x".into(),
            metric: "MsBetweenPresents".into(),
            pid,
            swap_chain: chain.into(),
            window: "full".into(),
        }
    }

    fn row(pid: u32, chain: &str, dropped: &str, ms: &str) -> String {
        format!(
            "game.exe,{pid},{chain},DXGI,1,0,0,Hardware: Independent Flip,{dropped},1.0,{ms},16.7,0.2"
        )
    }

    fn csv(rows: &[String]) -> String {
        let mut s = String::from(HDR);
        for r in rows {
            s.push('\n');
            s.push_str(r);
        }
        s.push('\n');
        s
    }

    fn run(text: &str, c: &Capture) -> Result<Trace, String> {
        parse(text.as_bytes(), c)
    }

    #[test]
    fn parses_basic_trace_and_excludes_leading_zero() {
        let t = run(
            &csv(&[
                row(42, "0x1", "0", "0.000"),
                row(42, "0x1", "0", "16.667"),
                row(42, "0x1", "1", "33.5"),
            ]),
            &cap(42, "0x1"),
        )
        .unwrap();
        assert_eq!(t.intervals, vec![16.667, 33.5]);
        assert_eq!(t.excluded, 1);
        assert_eq!(t.dropped, Some(1));
        assert_eq!(t.selected_rows, 3);
        assert_eq!(t.other_rows, 0);
        assert!(t.limitations.iter().any(|l| l.contains("no predecessor")));
    }

    #[test]
    fn positive_first_interval_is_kept() {
        let t = run(&csv(&[row(42, "0x1", "0", "12.5")]), &cap(42, "0x1")).unwrap();
        assert_eq!(t.intervals, vec![12.5]);
        assert_eq!(t.excluded, 0);
    }

    #[test]
    fn zero_after_first_row_is_an_error_with_line() {
        let e = run(
            &csv(&[row(42, "0x1", "0", "16"), row(42, "0x1", "0", "0.000")]),
            &cap(42, "0x1"),
        )
        .unwrap_err();
        assert!(
            e.contains("line 3") && e.contains("strictly positive"),
            "{e}"
        );
    }

    #[test]
    fn two_leading_zeros_second_is_an_error() {
        let e = run(
            &csv(&[row(42, "0x1", "0", "0"), row(42, "0x1", "0", "0")]),
            &cap(42, "0x1"),
        )
        .unwrap_err();
        assert!(e.contains("line 3"), "{e}");
    }

    #[test]
    fn only_a_zero_row_has_no_intervals() {
        let e = run(&csv(&[row(42, "0x1", "0", "0")]), &cap(42, "0x1")).unwrap_err();
        assert!(e.contains("no valid intervals"), "{e}");
    }

    #[test]
    fn rejects_bad_values_without_coercion() {
        for bad in [
            "NaN", "nan", "inf", "-inf", "Infinity", "-1", "-0", "abc", "", "1,5", "1..2", "--3",
            "0x10",
        ] {
            let quoted = if bad.contains(',') {
                format!("\"{bad}\"")
            } else {
                bad.to_string()
            };
            let e = run(
                &csv(&[row(42, "0x1", "0", "16"), row(42, "0x1", "0", &quoted)]),
                &cap(42, "0x1"),
            )
            .unwrap_err();
            assert!(
                e.contains("line 3") && e.contains("MsBetweenPresents"),
                "{bad}: {e}"
            );
        }
        // overflow to infinity
        let e = run(&csv(&[row(42, "0x1", "0", "1e999")]), &cap(42, "0x1")).unwrap_err();
        assert!(e.contains("not finite"), "{e}");
    }

    #[test]
    fn empty_and_header_only_inputs() {
        assert!(run("", &cap(1, "0x1")).unwrap_err().contains("empty input"));
        assert!(run("\n\n", &cap(1, "0x1")).is_err());
        let e = run(&format!("{HDR}\n"), &cap(1, "0x1")).unwrap_err();
        assert!(e.contains("no data rows"), "{e}");
    }

    #[test]
    fn missing_and_duplicate_headers() {
        let e = run("ProcessID,SwapChainAddress\n1,0x1\n", &cap(1, "0x1")).unwrap_err();
        assert!(
            e.contains("MsBetweenPresents") && e.contains("summary"),
            "{e}"
        );
        let e = run(
            "MsBetweenPresents,SwapChainAddress\n1,0x1\n",
            &cap(1, "0x1"),
        )
        .unwrap_err();
        assert!(e.contains("ProcessID"), "{e}");
        let e = run("MsBetweenPresents,ProcessID\n1,1\n", &cap(1, "0x1")).unwrap_err();
        assert!(e.contains("SwapChainAddress"), "{e}");
        let e = run(
            "ProcessID,SwapChainAddress,MsBetweenPresents,MsBetweenPresents\n1,0x1,5,6\n",
            &cap(1, "0x1"),
        )
        .unwrap_err();
        assert!(
            e.contains("duplicate header") && e.contains("MsBetweenPresents"),
            "{e}"
        );
        // headers are case-sensitive
        let e = run(
            "processid,SwapChainAddress,MsBetweenPresents\n1,0x1,5\n",
            &cap(1, "0x1"),
        )
        .unwrap_err();
        assert!(e.contains("ProcessID"), "{e}");
    }

    #[test]
    fn newer_schema_is_named_as_unsupported() {
        let e = run(
            "Application,ProcessID,SwapChainAddress,FrameTime\ng,1,0x1,16\n",
            &cap(1, "0x1"),
        )
        .unwrap_err();
        assert!(e.contains("FrameTime") && e.contains("unsupported"), "{e}");
    }

    #[test]
    fn summary_without_raw_timings_is_rejected() {
        let e = run("Application,Avg FPS,P99\ngame.exe,60,20\n", &cap(1, "0x1")).unwrap_err();
        assert!(e.contains("missing required column"), "{e}");
    }

    #[test]
    fn bom_crlf_quotes_and_extra_columns() {
        let mut s = String::from("\u{feff}");
        s.push_str(
            "\"Application\",\"ProcessID\",\"SwapChainAddress\",\"MsBetweenPresents\",Extra\r\n",
        );
        s.push_str("\"my, game.exe\",7,0x0000000000ABCDEF,\"16.5\",\"a \"\"quoted\"\" thing\"\r\n");
        s.push_str("\"my, game.exe\",7,0xabcdef,17.25,x\r\n");
        let t = run(&s, &cap(7, "0xABCDEF")).unwrap();
        assert_eq!(t.intervals, vec![16.5, 17.25]);
        assert_eq!(t.dropped, None);
        assert!(
            t.limitations
                .iter()
                .any(|l| l.contains("no Dropped column"))
        );
    }

    #[test]
    fn quoted_field_with_embedded_newline() {
        let s = "Application,ProcessID,SwapChainAddress,MsBetweenPresents\n\"a\nb\",1,0x1,9.5\n";
        assert_eq!(run(s, &cap(1, "0x1")).unwrap().intervals, vec![9.5]);
    }

    #[test]
    fn selection_by_pid_and_chain_with_hex_normalisation() {
        let rows = [
            row(42, "0x1", "0", "10"),
            row(42, "0x2", "0", "20"),
            row(43, "0x1", "0", "30"),
            row(42, "0x0000000000000001", "0", "11"),
        ];
        let t = run(&csv(&rows), &cap(42, "0x1")).unwrap();
        assert_eq!(t.intervals, vec![10.0, 11.0]);
        assert_eq!(t.other_rows, 2);
        let t = run(&csv(&rows), &cap(42, "0X2")).unwrap();
        assert_eq!(t.intervals, vec![20.0]);
        let t = run(&csv(&rows), &cap(43, "0x1")).unwrap();
        assert_eq!(t.intervals, vec![30.0]);
    }

    #[test]
    fn missing_selection_lists_candidates() {
        let rows = [
            row(42, "0x1", "0", "10"),
            row(42, "0x1", "0", "10"),
            row(43, "0x9", "0", "30"),
        ];
        let e = run(&csv(&rows), &cap(99, "0x1")).unwrap_err();
        assert!(e.contains("no rows match pid 99"), "{e}");
        assert!(
            e.contains("(42, 0x1, 2)") && e.contains("(43, 0x9, 1)"),
            "{e}"
        );
        assert!(e.contains("Select one explicitly"), "{e}");
        // pid matches but chain does not
        let e = run(&csv(&rows), &cap(42, "0x9")).unwrap_err();
        assert!(e.contains("no rows match"), "{e}");
    }

    #[test]
    fn empty_swap_chain_selection_is_refused() {
        let e = run(&csv(&[row(1, "0x1", "0", "5")]), &cap(1, "  ")).unwrap_err();
        assert!(e.contains("swap_chain"), "{e}");
    }

    #[test]
    fn inaccurate_labels_are_refused() {
        let mut c = cap(1, "0x1");
        c.metric = "MsBetweenDisplayChange".into();
        let e = run(&csv(&[row(1, "0x1", "0", "5")]), &c).unwrap_err();
        assert!(e.contains("unsupported capture metric"), "{e}");
        let mut c = cap(1, "0x1");
        c.source = "game-native".into();
        let e = run(&csv(&[row(1, "0x1", "0", "5")]), &c).unwrap_err();
        assert!(e.contains("unsupported capture source"), "{e}");
    }

    #[test]
    fn dropped_column_values_are_validated() {
        let e = run(&csv(&[row(1, "0x1", "2", "5")]), &cap(1, "0x1")).unwrap_err();
        assert!(e.contains("invalid Dropped"), "{e}");
        let e = run(&csv(&[row(1, "0x1", "", "5")]), &cap(1, "0x1")).unwrap_err();
        assert!(e.contains("invalid Dropped"), "{e}");
        // other processes' Dropped values are not inspected
        let t = run(
            &csv(&[row(2, "0x1", "garbage", "5"), row(1, "0x1", "0", "6")]),
            &cap(1, "0x1"),
        )
        .unwrap();
        assert_eq!(t.dropped, Some(0));
    }

    #[test]
    fn invalid_pid_is_an_error() {
        let e = run(
            "ProcessID,SwapChainAddress,MsBetweenPresents\nx,0x1,5\n",
            &cap(1, "0x1"),
        )
        .unwrap_err();
        assert!(e.contains("line 2") && e.contains("ProcessID"), "{e}");
        let e = run(
            "ProcessID,SwapChainAddress,MsBetweenPresents\n-1,0x1,5\n",
            &cap(1, "0x1"),
        )
        .unwrap_err();
        assert!(e.contains("ProcessID"), "{e}");
    }

    #[test]
    fn ragged_rows_are_malformed() {
        let e = run(
            "ProcessID,SwapChainAddress,MsBetweenPresents\n1,0x1\n",
            &cap(1, "0x1"),
        )
        .unwrap_err();
        assert!(e.contains("malformed CSV"), "{e}");
        let e = run(
            "ProcessID,SwapChainAddress,MsBetweenPresents\n1,0x1,5,6\n",
            &cap(1, "0x1"),
        )
        .unwrap_err();
        assert!(e.contains("malformed CSV"), "{e}");
    }

    #[test]
    fn unterminated_quote_does_not_panic() {
        let r = run(
            "ProcessID,SwapChainAddress,MsBetweenPresents\n1,0x1,\"5\n",
            &cap(1, "0x1"),
        );
        assert!(r.is_err());
    }

    #[test]
    fn invalid_utf8_is_an_error() {
        let mut bytes = b"ProcessID,SwapChainAddress,MsBetweenPresents\n1,0x1,".to_vec();
        bytes.extend_from_slice(&[0xFF, 0xFE]);
        bytes.push(b'\n');
        let e = parse(&bytes[..], &cap(1, "0x1")).unwrap_err();
        assert!(e.contains("UTF-8"), "{e}");
        let bad_header = [b'P', 0xFF, b',', b'x', b'\n', b'1', b',', b'2', b'\n'];
        assert!(parse(&bad_header[..], &cap(1, "0x1")).is_err());
    }

    #[test]
    fn binary_garbage_does_not_panic() {
        let junk: Vec<u8> = (0..4096u32)
            .map(|i| (i.wrapping_mul(2654435761) >> 13) as u8)
            .collect();
        assert!(parse(&junk[..], &cap(1, "0x1")).is_err());
    }

    #[test]
    fn limits_are_enforced() {
        let c = cap(1, "0x1");
        let text = csv(&[row(1, "0x1", "0", "5"), row(1, "0x1", "0", "6")]);
        let tight = Limits {
            max_bytes: 64,
            ..Limits::default()
        };
        let e = parse_with_limits(text.as_bytes(), &c, tight).unwrap_err();
        assert!(e.contains("byte limit"), "{e}");
        let tight = Limits {
            max_line: 40,
            ..Limits::default()
        };
        let e = parse_with_limits(text.as_bytes(), &c, tight).unwrap_err();
        assert!(e.contains("line exceeds"), "{e}");
        let tight = Limits {
            max_rows: 1,
            ..Limits::default()
        };
        let e = parse_with_limits(text.as_bytes(), &c, tight).unwrap_err();
        assert!(e.contains("data rows"), "{e}");
        // just inside the limit still works
        let ok = Limits {
            max_rows: 2,
            ..Limits::default()
        };
        assert_eq!(
            parse_with_limits(text.as_bytes(), &c, ok)
                .unwrap()
                .intervals
                .len(),
            2
        );
    }

    #[test]
    fn oversized_line_in_a_quoted_field_is_rejected() {
        let mut s = String::from("Application,ProcessID,SwapChainAddress,MsBetweenPresents\n\"");
        s.push_str(&"a".repeat(MAX_LINE_BYTES + 10));
        s.push_str("\",1,0x1,5\n");
        let e = run(&s, &cap(1, "0x1")).unwrap_err();
        assert!(e.contains("line exceeds"), "{e}");
    }

    #[test]
    fn many_candidates_stay_bounded() {
        let rows: Vec<String> = (0..500u32)
            .map(|i| row(1000 + i, "0x1", "0", "5"))
            .collect();
        let e = run(&csv(&rows), &cap(1, "0x1")).unwrap_err();
        assert!(e.contains("..."), "{e}");
    }

    #[test]
    fn large_trace_parses() {
        let mut rows = Vec::with_capacity(200_001);
        for i in 0..200_000u32 {
            rows.push(row(
                42,
                "0x1",
                "0",
                &format!("{}.{:03}", 10 + i % 7, i % 1000),
            ));
        }
        rows.push(row(43, "0x2", "0", "1"));
        let t = run(&csv(&rows), &cap(42, "0x1")).unwrap();
        assert_eq!(t.intervals.len(), 200_000);
        assert_eq!(t.other_rows, 1);
    }

    #[test]
    fn trace_to_metrics_end_to_end_and_json_round_trip() {
        let mut rows = vec![row(42, "0x1", "0", "0.000")];
        for _ in 0..99 {
            rows.push(row(42, "0x1", "0", "30"));
        }
        rows.push(row(42, "0x1", "1", "100"));
        let t = run(&csv(&rows), &cap(42, "0x1")).unwrap();
        assert_eq!(t.intervals.len(), 100);
        let m = crate::metrics::compute(&t.intervals, 30).unwrap();
        assert!((m.average_fps - 32.5733).abs() < 5e-5);
        assert_eq!(t.dropped, Some(1));
        let s = serde_json::to_string(&t).unwrap();
        let back: Trace = serde_json::from_str(&s).unwrap();
        assert_eq!(t, back);
    }

    #[test]
    fn identical_input_gives_identical_output() {
        let text = csv(&[row(1, "0x1", "0", "5.5"), row(1, "0x1", "0", "6.25")]);
        assert_eq!(
            run(&text, &cap(1, "0x1")).unwrap(),
            run(&text, &cap(1, "0x1")).unwrap()
        );
    }

    #[test]
    fn normalize_chain_cases() {
        assert_eq!(normalize_chain("0x0000"), "0x0");
        assert_eq!(normalize_chain("0X00AbC"), "0xabc");
        assert_eq!(normalize_chain("0xZZ"), "0xZZ");
        assert_eq!(normalize_chain("0x"), "0x");
        assert_eq!(normalize_chain("chain-a"), "chain-a");
        assert_eq!(
            normalize_chain("0x10000000000000000"),
            "0x10000000000000000"
        );
    }
}
