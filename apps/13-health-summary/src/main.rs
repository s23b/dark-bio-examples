//! Summarizes recorded measurements, conditions, prescriptions and ECGs.

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, ReadDir};
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};

/// Maximum report size within the Ark's 1 MiB standard output limit.
const MAX_REPORT_BYTES: usize = 1024 * 1024;
/// Maximum entries shown per list, with the remainder counted.
const MAX_ROWS: usize = 20;
/// Required entry paths in report order, with fallback names.
const READINGS: [(&str, &str); 4] = [
    ("measurements/general-heart-rate/heart-rate", "Heart rate"),
    (
        "measurements/general-body-weight/body-weight",
        "Body weight",
    ),
    (
        "measurements/general-blood-pressure/systolic-blood-pressure",
        "Systolic blood pressure",
    ),
    (
        "measurements/general-blood-pressure/diastolic-blood-pressure",
        "Diastolic blood pressure",
    ),
];

/// Prints the manifest or a complete report, returning failure on read errors.
fn main() {
    let mut args = std::env::args_os().skip(1);
    let Some(root) = args.next() else {
        print!(
            r#"manifest = 1

[app]
name = "Health Summary"
version = "1.0.0"

[reads]
health = "2.0"
paths = [
    "v1/health/measurements/general-heart-rate/heart-rate",
    "v1/health/measurements/general-body-weight/body-weight",
    "v1/health/measurements/general-blood-pressure/systolic-blood-pressure",
    "v1/health/measurements/general-blood-pressure/diastolic-blood-pressure",
    "v1/health/clinical-records/conditions",
]
optional = [
    "v1/health/clinical-records/medications",
    "v1/health/signals",
]

[listing]
language = "en"
icon = "📋"
summary = "Summarizes recorded measurements, conditions, prescriptions and ECG lengths."
category = "tools"
license = "BSD-3-Clause"
source = "https://github.com/dark-bio/examples/tree/main/apps/13-health-summary"
keywords = ["health records", "measurements", "ECG"]
description = '''
Reads heart rate, body weight and blood pressure records. Shows entry counts, numeric ranges by exact unit and counts of recorded time fields.

Counts condition records by code and recorded status. Prescription records and ECG lengths appear when their optional data is available. Other medication resource types are counted separately.

Statuses are as each source recorded them and may be out of date. Times are shown as supplied, without comparison or normalization. The summary does not diagnose, reconcile medications, convert units or interpret ECG waveforms.
'''

[listing.purposes]
"v1/health/measurements/general-heart-rate/heart-rate" = "Count heart rate entries and time fields, and show ranges by exact unit"
"v1/health/measurements/general-body-weight/body-weight" = "Count body weight entries and time fields, and show ranges by exact unit"
"v1/health/measurements/general-blood-pressure/systolic-blood-pressure" = "Count systolic pressure entries and time fields, and show ranges by exact unit"
"v1/health/measurements/general-blood-pressure/diastolic-blood-pressure" = "Count diastolic pressure entries and time fields, and show ranges by exact unit"
"v1/health/clinical-records/conditions" = "Count condition records by code and each recorded clinical status"
"v1/health/clinical-records/medications" = "Optionally count prescription codes and statuses, and other medication types"
"v1/health/signals" = "Optionally summarize ECG lengths, channel counts and sample counts"
"#
        );
        return;
    };
    if args.next().is_some() {
        eprintln!("health-summary accepts one data root");
        std::process::exit(2);
    }

    // Withhold partial reports when a granted view cannot be read
    match report(Path::new(&root)) {
        Ok(report) => print!("{report}"),
        Err(error) => {
            eprintln!("health-summary failed: {error}");
            std::process::exit(1);
        }
    }
}

/// Builds all sections in stable order using only the declared view paths.
fn report(root: &Path) -> io::Result<String> {
    let health = root.join("v1/health");
    let mut evidence = String::from("## Evidence\n\n");
    let (entries, populated) = readings(&health, &mut evidence)?;
    clinical(
        &health.join("clinical-records/conditions"),
        "Condition",
        "Recorded conditions",
        false,
        false,
        &mut evidence,
    )?;
    clinical(
        &health.join("clinical-records/medications"),
        "MedicationRequest",
        "Recorded prescriptions",
        true,
        true,
        &mut evidence,
    )?;
    signals(&health.join("signals"), &mut evidence)?;

    // Put the finding before its evidence, including a zero-entry finding
    let mut output = format!(
        "# Health Record Summary\n\nThe records contain {entries} measurement entries across {populated} of the 4 requested measurements.\n\n"
    );
    append(&mut output, &evidence)?;
    append(
        &mut output,
        "## Method\n\nEach measurement count includes every reading in that entry. The listed codes describe what the entry covers; readings do not identify their individual codes. Numeric minima and maxima are grouped by the exact unit. Time fields are counted, including readings without one. Times are shown as supplied by the Ark; the app does not compare, round or convert them.\n\nConditions and prescriptions include records in Unrecognized and count once per distinct system and code in each record. Records appearing under several entries are counted once by identity. Each distinct recorded status counts once for that code in that record. Unfamiliar codes are retained; missing codes and statuses are counted separately. Statuses are as each source recorded them. Other medication resource types are counted separately from prescriptions.\n\nEach ECG recording counts once by identity. ECG length is the number of sample rows multiplied by the period in milliseconds, divided by 1000 to give seconds.\n\n## Limitations\n\nRecorded statuses may be out of date. These counts do not establish whether a condition is active or a medication is current or being taken. Times are kept as supplied and are not compared, so the report establishes no chronology. Measurements combine sources without unit conversion or checks against reference ranges.\n\nPrescription codes come only from the recorded medication coding; medication references are not resolved. ECG length includes rows with missing or out-of-range samples. Waveforms are not interpreted. Missing data is not evidence that a measurement, condition, prescription or recording never existed. An unavailable optional view can mean access was declined or the data is absent.\n",
    )?;
    Ok(output)
}

/// Creates a malformed-view error without quoting health values.
fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

/// Adds the view path to an error while preserving its kind.
fn at(path: &Path, error: io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}

/// Appends a fragment within the report's memory and stdout budget.
fn append(output: &mut String, fragment: &str) -> io::Result<()> {
    if output.len() + fragment.len() > MAX_REPORT_BYTES {
        return Err(invalid("report exceeds 1 MiB"));
    }
    output.push_str(fragment);
    Ok(())
}

/// Writes escaped cells in a table whose columns also align in plain text.
fn table<const N: usize>(
    output: &mut String,
    headings: [&str; N],
    rows: &[[String; N]],
) -> io::Result<()> {
    let headings = headings.map(str::to_owned);
    let widths: [usize; N] = std::array::from_fn(|column| {
        rows.iter()
            .map(|row| row[column].chars().count())
            .chain(std::iter::once(headings[column].chars().count()))
            .max()
            .unwrap()
            .max(3)
    });
    let separators = widths.map(|width| "-".repeat(width));
    for row in [&headings, &separators].into_iter().chain(rows) {
        append(output, "|")?;
        for (value, width) in row.iter().zip(widths) {
            append(output, &format!(" {value:<width$} |"))?;
        }
        append(output, "\n")?;
    }
    append(output, "\n")
}

/// Escapes view text for plain Markdown and suppresses control characters.
fn cell(value: &str) -> String {
    let mut output = String::new();
    for ch in value.chars() {
        match ch {
            '&' | '<' | '>' | '|' | '\\' | '`' | '*' | '_' | '[' | ']' | '#' | '!' => {
                output.push('\\');
                output.push(ch);
            }
            ch if ch.is_control()
                || matches!(ch, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}') =>
            {
                output.push(' ');
            }
            _ => output.push(ch),
        }
    }
    output
}

/// Reads a UTF-8 document, retaining the filesystem error kind.
fn text(path: &Path) -> io::Result<String> {
    fs::read_to_string(path).map_err(|error| at(path, error))
}

/// Reads one UTF-8 line without stripping empty TSV fields.
fn read_line(reader: &mut impl BufRead, line: &mut String) -> io::Result<bool> {
    line.clear();
    let size = reader.read_line(line)?;
    if line.ends_with('\n') {
        line.pop();
        if line.ends_with('\r') {
            line.pop();
        }
    }
    Ok(size != 0)
}

/// Visits nonempty lines, attaching line numbers to parse failures.
fn scan(
    reader: &mut impl BufRead,
    mut visit: impl FnMut(&str) -> io::Result<()>,
) -> io::Result<()> {
    let mut line = String::new();
    let mut count = 0;
    while read_line(reader, &mut line)? {
        count += 1;
        if !line.trim().is_empty() {
            visit(&line).map_err(|error| invalid(format!("line {count}: {error}")))?;
        }
    }
    Ok(())
}

/// Visits a file's lines without holding the entire view in memory.
fn lines(path: &Path, visit: impl FnMut(&str) -> io::Result<()>) -> io::Result<()> {
    let file = File::open(path).map_err(|error| at(path, error))?;
    scan(&mut BufReader::new(file), visit).map_err(|error| at(path, error))
}

/// Identifies entries by their `codes` file and sorts child directories.
///
/// An empty `codes` file still identifies an entry, including Unrecognized.
fn children(entries: ReadDir) -> io::Result<(bool, Vec<PathBuf>)> {
    let mut paths = Vec::new();
    let mut is_entry = false;
    for entry in entries {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            return Err(invalid("view directory contains a symlink"));
        }
        is_entry |= entry.file_name() == "codes" && kind.is_file();
        if kind.is_dir() {
            paths.push(entry.path());
        }
    }
    paths.sort();
    Ok((is_entry, paths))
}

/// Visits listed entries in sorted path order, including Unrecognized.
///
/// Groups may contain only child groups or be empty when no records are present.
fn visit_entries(
    path: &Path,
    entries: ReadDir,
    visit: &mut impl FnMut(&Path) -> io::Result<()>,
) -> io::Result<()> {
    let (is_entry, paths) = children(entries).map_err(|error| at(path, error))?;
    if is_entry {
        return visit(path);
    }
    for child in paths {
        match fs::read_dir(&child) {
            Ok(entries) => visit_entries(&child, entries, visit)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            Err(error) => return Err(at(&child, error)),
        }
    }
    Ok(())
}

/// Counts reading entries with numeric extrema grouped by their exact unit.
#[derive(Default)]
struct Summary {
    /// Number of entries, including text and coded values.
    count: u64,
    /// Entry counts per recorded time field, with an empty key for none.
    time_fields: BTreeMap<String, u64>,
    /// Numeric extrema per unit, without conversion or source selection.
    extrema: BTreeMap<String, (f64, f64)>,
}

/// Reads required TSV columns by name, tolerating reordered and extra columns.
fn summarize(reader: &mut impl BufRead) -> io::Result<Summary> {
    let mut summary = Summary::default();
    let mut columns = None;
    scan(reader, |line| {
        let fields: Vec<_> = line.split('\t').collect();
        let Some(indices) = &columns else {
            let mut indices = Vec::new();
            for name in ["time", "time_field", "value", "unit", "source"] {
                if fields.iter().filter(|field| **field == name).count() != 1 {
                    return Err(invalid(format!("expected one {name} column")));
                }
                indices.push(fields.iter().position(|field| *field == name).unwrap());
            }
            columns = Some(indices);
            return Ok(());
        };

        // Retain fields needed by the summary, leaving sources anonymous
        let row = indices
            .iter()
            .map(|index| {
                fields
                    .get(*index)
                    .copied()
                    .ok_or_else(|| invalid("short TSV row"))
            })
            .collect::<io::Result<Vec<_>>>()?;
        let unit = row[3];
        summary.count += 1;
        *summary.time_fields.entry(row[1].into()).or_default() += 1;
        if let Ok(value) = row[2].parse::<f64>() {
            if !value.is_finite() {
                return Err(invalid("numeric value is not finite"));
            }
            let range = summary.extrema.entry(unit.into()).or_insert((value, value));
            range.0 = range.0.min(value);
            range.1 = range.1.max(value);
        }
        Ok(())
    })?;
    if columns.is_none() {
        return Err(invalid("entries has no TSV header"));
    }
    Ok(summary)
}

/// Formats a value with its unit, explicitly marking an absent unit.
fn quantity(value: &str, unit: &str) -> String {
    format!(
        "{} {}",
        cell(value),
        cell(if unit.is_empty() {
            "(unit unspecified)"
        } else {
            unit
        })
    )
}

/// Formats numeric ranges in unit order, counting any omitted units.
fn extrema(summary: &Summary, maximum: bool) -> String {
    if summary.extrema.is_empty() {
        return "No numeric data".into();
    }
    let mut values = summary
        .extrema
        .iter()
        .take(MAX_ROWS)
        .map(|(unit, (min, max))| quantity(&if maximum { *max } else { *min }.to_string(), unit))
        .collect::<Vec<_>>();
    if summary.extrema.len() > MAX_ROWS {
        values.push(format!(
            "{} more units omitted",
            summary.extrema.len() - MAX_ROWS
        ));
    }
    values.join("; ")
}

/// Reads required entries directly, returning reading and populated-entry counts.
fn readings(path: &Path, output: &mut String) -> io::Result<(u64, usize)> {
    let mut total = 0;
    let mut populated = 0;
    for (entry, fallback) in READINGS {
        let entry = path.join(entry);
        let entries = entry.join("entries");
        let summary = match File::open(&entries) {
            Ok(file) => {
                summarize(&mut BufReader::new(file)).map_err(|error| at(&entries, error))?
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Summary::default(),
            Err(error) => return Err(at(&entries, error)),
        };

        // Use the supplied name when present, without requiring a nonempty value
        total += summary.count;
        populated += usize::from(summary.count > 0);
        let name = match text(&entry.join("name")) {
            Ok(name) => name,
            Err(error) if error.kind() == io::ErrorKind::NotFound => fallback.into(),
            Err(error) => return Err(error),
        };
        append(
            output,
            &format!(
                "### {}\n\nRecorded entries: {}.",
                cell(&name),
                summary.count
            ),
        )?;
        coverage(&entry.join("codes"), output)?;
        let rows = [
            ("Minimum", extrema(&summary, false)),
            ("Maximum", extrema(&summary, true)),
        ]
        .map(|(label, value)| [label.to_owned(), value]);
        table(output, ["Measure", "Recorded value"], &rows)?;

        // Show only time fields present in the records
        let fields = summary.time_fields;
        let rows: Vec<_> = fields
            .iter()
            .take(MAX_ROWS)
            .map(|(field, count)| {
                [
                    cell(if field.is_empty() { "None" } else { field }),
                    count.to_string(),
                ]
            })
            .collect();
        table(output, ["Recorded time field", "Entries"], &rows)?;
        omitted(output, fields.len(), "time fields")?;
    }
    Ok((total, populated))
}

/// Appends consecutive codes by system, counting codes beyond the list limit.
fn coverage(path: &Path, output: &mut String) -> io::Result<()> {
    // Retain displayed codes to choose each run's final separator
    let mut count = 0;
    let mut codes: Vec<Coding> = Vec::new();
    let result = lines(path, |line| {
        let (system, code) = line
            .split_once('\t')
            .filter(|(_, code)| !code.contains('\t'))
            .ok_or_else(|| invalid("expected system and code columns"))?;
        if count < MAX_ROWS {
            codes.push((system.into(), code.into()));
        }
        count += 1;
        Ok(())
    });
    match result {
        Ok(()) => (),
        Err(error) if error.kind() == io::ErrorKind::NotFound => (),
        Err(error) => return Err(error),
    }

    // Keep source order and name each system once per consecutive run
    for (index, group) in codes.chunk_by(|a, b| a.0 == b.0).enumerate() {
        append(output, if index == 0 { " Codes covered: " } else { "; " })?;
        append(output, &coding_label(&group[0], false))?;
        for (index, (_, code)) in group.iter().enumerate().skip(1) {
            append(
                output,
                if index + 1 == group.len() {
                    " and "
                } else {
                    ", "
                },
            )?;
            append(output, &cell(code))?;
        }
    }
    if count > 0 {
        append(output, ".")?;
    }
    append(output, "\n\n")?;
    omitted(output, count, "codes")
}

/// Counts entries beyond a displayed list's row limit.
fn omitted(output: &mut String, count: usize, noun: &str) -> io::Result<()> {
    if count > MAX_ROWS {
        append(
            output,
            &format!("{} more {noun} omitted.\n\n", count - MAX_ROWS),
        )?;
    }
    Ok(())
}

/// Recorded coding system and code, with an empty system when unspecified.
type Coding = (String, String);

/// Record counts and their recorded statuses for one code or an absent code.
#[derive(Default)]
struct Records {
    /// Number of records containing this code, counting duplicates once.
    count: u64,
    /// Number of records carrying each status, with `None` for no status code.
    statuses: BTreeMap<Option<Coding>, u64>,
}

/// Counts from listed entries of one clinical group, deduplicated by identity.
#[derive(Default)]
struct ClinicalSummary {
    /// Identities already counted in this group.
    seen: BTreeSet<String>,
    /// Counts for the requested resource type, grouped by code.
    records: BTreeMap<Option<Coding>, Records>,
    /// Counts of other medication resource types.
    other_types: BTreeMap<String, u64>,
}

/// Collects distinct system and code pairs without interpreting their meaning.
fn codings(concept: &Value) -> BTreeSet<Coding> {
    concept["coding"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|coding| {
            let code = coding["code"].as_str().filter(|code| !code.is_empty())?;
            let system = coding["system"].as_str().unwrap_or_default();
            Some((system.into(), code.into()))
        })
        .collect()
}

/// Counts clinical records by code and status without selecting a status by time.
///
/// Counts other resource types separately when `count_other_types` is set.
fn count_records(
    reader: &mut impl BufRead,
    resource_type: &str,
    count_other_types: bool,
    summary: &mut ClinicalSummary,
) -> io::Result<()> {
    scan(reader, |line| {
        let entry: Value =
            serde_json::from_str(line).map_err(|_| invalid("invalid clinical JSON"))?;
        let actual_type = entry["resourceType"]
            .as_str()
            .filter(|value| !value.is_empty())
            .ok_or_else(|| invalid("clinical entry has no resource type"))?;
        if actual_type != resource_type && !count_other_types {
            return Err(invalid(format!("clinical entry is not a {resource_type}")));
        }
        let id = entry["id"]
            .as_str()
            .filter(|id| {
                id.len() == 16
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            })
            .ok_or_else(|| invalid("clinical entry has invalid identity"))?;
        if !summary.seen.insert(id.into()) {
            return Ok(());
        }
        if actual_type != resource_type {
            *summary.other_types.entry(actual_type.into()).or_default() += 1;
            return Ok(());
        }

        // Codeable concepts and prescription statuses have different shapes
        let (codes, statuses) = if resource_type == "Condition" {
            (codings(&entry["code"]), codings(&entry["clinicalStatus"]))
        } else {
            let statuses = entry["status"]
                .as_str()
                .filter(|status| !status.is_empty())
                .map(|status| (String::new(), status.into()))
                .into_iter()
                .collect();
            (codings(&entry["medicationCodeableConcept"]), statuses)
        };
        let mut codes: BTreeSet<_> = codes.into_iter().map(Some).collect();
        let mut statuses: BTreeSet<_> = statuses.into_iter().map(Some).collect();
        if codes.is_empty() {
            codes.insert(None);
        }
        if statuses.is_empty() {
            statuses.insert(None);
        }

        // A record can contribute to several codes and several recorded statuses
        for code in codes {
            let record = summary.records.entry(code).or_default();
            record.count += 1;
            for status in &statuses {
                *record.statuses.entry(status.clone()).or_default() += 1;
            }
        }
        Ok(())
    })
}

/// Labels a coding while retaining unfamiliar systems and unspecified systems.
fn coding_label(coding: &Coding, status: bool) -> String {
    let (system, code) = coding;
    let label = match system.as_str() {
        "http://loinc.org" => "LOINC",
        "http://snomed.info/sct" => "SNOMED CT",
        "http://www.nlm.nih.gov/research/umls/rxnorm" => "RxNorm",
        "http://hl7.org/fhir/sid/icd-10" => "ICD-10",
        "http://hl7.org/fhir/sid/icd-10-cm" => "ICD-10-CM",
        "http://hl7.org/fhir/sid/icd-9-cm" => "ICD-9-CM",
        "http://hl7.org/fhir/sid/cvx" => "CVX",
        "http://hl7.org/fhir/sid/ndc" => "NDC",
        "http://www.whocc.no/atc" => "ATC",
        "http://terminology.hl7.org/CodeSystem/condition-clinical" if status => {
            return cell(code);
        }
        "" if status => return format!("{} (system unspecified)", cell(code)),
        "" => "System unspecified",
        other => other,
    };
    format!("{} {}", cell(label), cell(code))
}

/// Reports code and recorded status counts, or reports unavailable clinical data.
fn clinical(
    path: &Path,
    resource_type: &str,
    title: &str,
    optional: bool,
    count_other_types: bool,
    output: &mut String,
) -> io::Result<()> {
    append(output, &format!("### {title}\n\n"))?;
    let entries = match fs::read_dir(path) {
        Ok(entries) => entries,
        Err(error) if optional && unavailable(&error) => {
            append(
                output,
                "Not available (access declined or data absent).\n\n",
            )?;
            return Ok(());
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            append(output, "No data.\n\n")?;
            return Ok(());
        }
        Err(error) => return Err(at(path, error)),
    };
    let mut summary = ClinicalSummary::default();
    visit_entries(path, entries, &mut |entry| {
        let path = entry.join("records");
        match File::open(&path) {
            Ok(file) => count_records(
                &mut BufReader::new(file),
                resource_type,
                count_other_types,
                &mut summary,
            )
            .map_err(|error| at(&path, error)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(at(&path, error)),
        }
    })?;
    let records = summary.records;
    if records.is_empty() {
        append(output, "No data.\n\n")?;
    } else {
        let field = if resource_type == "Condition" {
            "clinicalStatus"
        } else {
            "status"
        };
        append(
            output,
            &format!("Counts by code and recorded `{field}`.\n\n"),
        )?;
        let mut rows = Vec::new();
        for (code, record) in records.iter().take(MAX_ROWS) {
            let mut statuses: Vec<_> = record
                .statuses
                .iter()
                .take(MAX_ROWS)
                .map(|(status, count)| {
                    let label = match status {
                        Some(coding) if resource_type == "Condition" => coding_label(coding, true),
                        Some((_, status)) => cell(status),
                        None => "Not recorded".into(),
                    };
                    format!("{label}: {count}")
                })
                .collect();
            if record.statuses.len() > MAX_ROWS {
                statuses.push(format!(
                    "{} more statuses omitted",
                    record.statuses.len() - MAX_ROWS
                ));
            }
            rows.push([
                code.as_ref()
                    .map_or_else(|| "Not recorded".into(), |code| coding_label(code, false)),
                record.count.to_string(),
                statuses.join("; "),
            ]);
        }
        table(
            output,
            ["Code", "Records", "Recorded status (records)"],
            &rows,
        )?;
        omitted(output, records.len(), "codes")?;
    }
    if count_other_types {
        let counts: Vec<_> = summary
            .other_types
            .iter()
            .take(MAX_ROWS)
            .map(|(kind, count)| format!("{}: {count}", cell(kind)))
            .collect();
        append(
            output,
            &format!(
                "Other medication resource types (records): {}.\n\n",
                if counts.is_empty() {
                    "None".into()
                } else {
                    counts.join("; ")
                }
            ),
        )?;
        omitted(output, summary.other_types.len(), "resource types")?;
    }
    Ok(())
}

/// Recognizes an omitted optional mount, including WASI capability denial.
fn unavailable(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied
    )
}

/// Reads a positive finite number from a signal's metadata.
fn positive(value: Option<&Value>, field: &str) -> io::Result<f64> {
    value
        .and_then(Value::as_f64)
        .filter(|value| value.is_finite() && *value > 0.0)
        .ok_or_else(|| invalid(format!("signal has invalid {field}")))
}

/// Reports ECG durations and channels after checking every physical sample row.
fn signals(path: &Path, output: &mut String) -> io::Result<()> {
    append(output, "### ECG recordings\n\n")?;
    let entries = match fs::read_dir(path) {
        Ok(entries) => entries,
        Err(error) if unavailable(&error) => {
            append(
                output,
                "Not available (access declined or data absent).\n\n",
            )?;
            return Ok(());
        }
        Err(error) => return Err(at(path, error)),
    };
    let mut recordings = BTreeMap::new();
    visit_entries(path, entries, &mut |entry| {
        let entries = fs::read_dir(entry).map_err(|error| at(entry, error))?;
        for recording in children(entries).map_err(|error| at(entry, error))?.1 {
            recordings
                .entry(recording.file_name().unwrap().to_owned())
                .or_insert(recording);
        }
        Ok(())
    })?;
    let mut count = 0;
    for recording in recordings.values() {
        let info_path = recording.join("info");
        let info = match text(&info_path) {
            Ok(info) => info,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        let info: Value = serde_json::from_str(&info)
            .map_err(|_| at(&info_path, invalid("invalid signal JSON")))?;
        let channels = info["channels"]
            .as_u64()
            .filter(|count| *count > 0)
            .ok_or_else(|| at(&info_path, invalid("signal has invalid channels")))?;
        let period = positive(
            info.get("period_ms").or_else(|| info.get("period")),
            "period",
        )
        .map_err(|error| at(&info_path, error))?;

        // Each row is one time point regardless of the number of channels
        let mut samples = 0_u64;
        let result = lines(&recording.join("samples"), |line| {
            let mut count = 0;
            for value in line.split('\t') {
                if !matches!(value, "E" | "L" | "U")
                    && !value.parse::<f64>().is_ok_and(|number| number.is_finite())
                {
                    return Err(invalid("signal sample is not a finite number or E, L, U"));
                }
                count += 1;
            }
            if count != channels {
                return Err(invalid("signal sample row has a different channel count"));
            }
            samples += 1;
            Ok(())
        });
        match result {
            Ok(()) => (),
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        }
        if let Some(count) = info.get("sample_count")
            && count.as_u64() != Some(samples)
        {
            return Err(at(
                &info_path,
                invalid("signal sample count differs from info"),
            ));
        }
        let duration = period * samples as f64 / 1000.0;
        if !duration.is_finite() {
            return Err(at(&info_path, invalid("signal duration is not finite")));
        }
        if count < MAX_ROWS {
            append(
                output,
                &format!(
                    "Recording {} started at {}.\n\n",
                    cell(&recording.file_name().unwrap().to_string_lossy()),
                    cell(info["start"].as_str().unwrap_or("an unknown time")),
                ),
            )?;
            table(
                output,
                ["Length", "Channels", "Sample rows"],
                &[[
                    format!("{duration}s"),
                    channels.to_string(),
                    samples.to_string(),
                ]],
            )?;
        }
        count += 1;
    }
    if count == 0 {
        append(output, "No data.\n\n")?;
    }
    omitted(output, count, "recordings")
}

/// Parsing and tree traversal checks using invented records.
#[cfg(test)]
mod tests {
    use super::*;

    /// Shortens known systems while retaining unfamiliar and unspecified systems.
    #[test]
    fn test_coding_labels_shorten_known_systems() {
        for (system, expected) in [
            ("http://hl7.org/fhir/sid/icd-10", "ICD-10 code"),
            ("http://hl7.org/fhir/sid/icd-10-cm", "ICD-10-CM code"),
            ("http://hl7.org/fhir/sid/icd-9-cm", "ICD-9-CM code"),
            ("http://hl7.org/fhir/sid/cvx", "CVX code"),
            ("http://hl7.org/fhir/sid/ndc", "NDC code"),
            ("http://www.whocc.no/atc", "ATC code"),
            (
                "https://example.org/codes",
                "https://example.org/codes code",
            ),
            ("", "System unspecified code"),
        ] {
            assert_eq!(
                coding_label(&(system.into(), "code".into()), false),
                expected,
                "{system}"
            );
        }
    }

    /// Reports entry counts separately from code coverage, including absent codes.
    #[test]
    fn test_measurement_code_coverage() {
        // Use the fixture readings with different entry metadata
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "target/test-measurement-codes-{}",
            std::process::id()
        ));
        let entry = root.join("measurements/general-heart-rate/heart-rate");
        fs::create_dir_all(&entry).unwrap();
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join(
                "../../fixtures/v1/health/measurements/general-heart-rate/heart-rate/entries",
            ),
            entry.join("entries"),
        )
        .unwrap();

        // Coverage describes the entry regardless of how many codes it carries
        for (codes, expected) in [
            (
                Some(
                    "http://loinc.org\t76477-9\nhttp://loinc.org\t8867-4\nhttp://loinc.org\t89271-1\nhttp://loinc.org\t89291-9\n",
                ),
                "Recorded entries: 3. Codes covered: LOINC 76477-9, 8867-4, 89271-1 and 89291-9.",
            ),
            (
                Some("http://loinc.org\t8867-4\n"),
                "Recorded entries: 3. Codes covered: LOINC 8867-4.",
            ),
            (None, "Recorded entries: 3."),
            (Some(""), "Recorded entries: 3."),
            (
                Some("http://loinc.org\tcode|[*]\u{202e}\n"),
                "Recorded entries: 3. Codes covered: LOINC code\\|\\[\\*\\] .",
            ),
            (
                Some(
                    "http://loinc.org\t76477-9\nhttp://loinc.org\t8867-4\nhttp://snomed.info/sct\t29303009\nhttp://snomed.info/sct\t195967001\nhttp://loinc.org\t11524-6\n",
                ),
                "Recorded entries: 3. Codes covered: LOINC 76477-9 and 8867-4; SNOMED CT 29303009 and 195967001; LOINC 11524-6.",
            ),
            (
                Some("urn:example:system|\tfirst*\nurn:example:system|\tlast[code]\n"),
                "Recorded entries: 3. Codes covered: urn:example:system\\| first\\* and last\\[code\\].",
            ),
        ] {
            match codes {
                Some(codes) => fs::write(entry.join("codes"), codes).unwrap(),
                None => fs::remove_file(entry.join("codes")).unwrap(),
            }
            let mut output = String::new();
            assert_eq!(readings(&root, &mut output).unwrap(), (3, 1), "{codes:?}");
            assert_eq!(output.split("\n\n").nth(1), Some(expected), "{codes:?}");
        }

        // The count label also reads naturally for one recorded entry
        let entries = fs::read_to_string(entry.join("entries")).unwrap();
        fs::write(
            entry.join("entries"),
            entries.split_inclusive('\n').take(2).collect::<String>(),
        )
        .unwrap();
        fs::write(entry.join("codes"), "http://loinc.org\t8867-4\n").unwrap();
        let mut output = String::new();
        assert_eq!(readings(&root, &mut output).unwrap(), (1, 1));
        assert_eq!(
            output.split("\n\n").nth(1),
            Some("Recorded entries: 1. Codes covered: LOINC 8867-4.")
        );
        fs::remove_dir_all(root).unwrap();
    }

    /// Bounds code coverage and fails when metadata cannot be read or parsed.
    #[test]
    fn test_measurement_code_limits_and_errors() {
        // Keep metadata failures separate from an absent codes file
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("target/test-code-limits-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let codes = root.join("codes");
        fs::write(&codes, [0xff]).unwrap();
        let error = coverage(&codes, &mut String::new()).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(
            error
                .to_string()
                .contains("stream did not contain valid UTF-8")
        );
        fs::write(&codes, "8867-4\n").unwrap();
        let error = coverage(&codes, &mut String::new()).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(
            error
                .to_string()
                .ends_with("line 1: expected system and code columns")
        );

        // Bound displayed codes while counting the remaining coverage
        fs::write(
            &codes,
            "http://loinc.org\t8867-4\n".repeat(20) + "http://snomed.info/sct\t29303009\n",
        )
        .unwrap();
        let mut output = String::new();
        coverage(&codes, &mut output).unwrap();
        assert_eq!(output.matches("8867-4").count(), 20);
        assert_eq!(output.matches("LOINC").count(), 1);
        assert!(!output.contains("SNOMED CT"));
        assert!(output.ends_with(" and 8867-4.\n\n1 more codes omitted.\n\n"));

        // Escaped code text shares the complete report's byte budget
        fs::write(
            &codes,
            format!("http://loinc.org\t{}\n", "|".repeat(524_288)),
        )
        .unwrap();
        let mut output = String::new();
        let error = coverage(&codes, &mut output).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert_eq!(error.to_string(), "report exceeds 1 MiB");
        assert!(output.len() <= 1_048_576);
        fs::remove_dir_all(root).unwrap();
    }

    /// Includes Unrecognized records and counts repeated identities once.
    #[test]
    fn test_tree_report_deduplicates_records_and_recordings() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
        let output = report(&root).unwrap();

        // Compare code counts without tying the check to column padding
        let rows: Vec<Vec<_>> = output
            .lines()
            .filter(|line| line.starts_with('|'))
            .map(|line| line.split('|').map(str::trim).collect())
            .collect();
        for expected in [
            vec![
                "",
                "SNOMED CT 195967001",
                "4",
                "Not recorded: 1; active: 2; resolved: 1",
                "",
            ],
            vec!["", "SNOMED CT 233678006", "1", "active: 1", ""],
            vec!["", "SNOMED CT 59621000", "1", "active: 1", ""],
            vec!["", "RxNorm 866924", "3", "active: 2; completed: 1", ""],
            vec!["", "RxNorm 312961", "1", "Not recorded: 1", ""],
            vec!["", "Not recorded", "1", "Not recorded: 1", ""],
            vec!["", "Not recorded", "1", "completed: 1", ""],
            vec![
                "",
                "urn:example:conditions unknown-condition",
                "1",
                "active: 1",
                "",
            ],
            vec![
                "",
                "urn:example:medications unknown-medication",
                "1",
                "active: 1",
                "",
            ],
        ] {
            assert!(rows.contains(&expected), "{expected:?}");
        }
        assert!(output.contains("Other medication resource types (records): Medication: 1."));
        assert_eq!(output.matches("Recording ").count(), 2);
        assert_eq!(
            output.matches("Recording 7777777777777777 started").count(),
            1
        );
        assert!(rows.contains(&vec!["", "0.04s", "3", "4", ""]));
        assert!(rows.contains(&vec!["", "0.006s", "1", "3", ""]));
    }

    /// Treats a listed readings file without rows as no data.
    #[test]
    fn test_header_only_entries() {
        let summary = summarize(&mut "time\ttime_field\tvalue\tunit\tsource\n".as_bytes()).unwrap();
        assert_eq!(summary.count, 0);
        assert!(summary.extrema.is_empty());
        assert!(summary.time_fields.is_empty());
    }

    /// Keeps units separate and accepts extra columns without assuming their order.
    #[test]
    fn test_mixed_units_and_reordered_columns() {
        let input = "source\tunit\ttime\tvalue\textra\ttime_field\na\tkg\t2025-01-03T09:00:00+02:00\t70.5\tx\teffectiveDateTime\nb\t[lb_av]\t2025-01-01\t154\tx\teffectiveDateTime\na\tkg\t2024-12/2025-01\t70\tx\teffectivePeriod\n";
        let summary = summarize(&mut input.as_bytes()).unwrap();
        assert_eq!(summary.count, 3);
        assert_eq!(summary.time_fields.get("effectiveDateTime"), Some(&2));
        assert_eq!(summary.time_fields.get("effectivePeriod"), Some(&1));
        assert_eq!(summary.extrema.get("kg"), Some(&(70.0, 70.5)));
        assert_eq!(summary.extrema.get("[lb_av]"), Some(&(154.0, 154.0)));
    }

    /// Counts text results and missing times without inventing numeric extrema.
    #[test]
    fn test_text_results_and_missing_times() {
        let summary = summarize(
            &mut "time\ttime_field\tvalue\tunit\tsource\n\t\tNo growth\t\ta\n\teffectiveTiming\tUnknown\t\tb\n".as_bytes(),
        ).unwrap();
        assert_eq!(summary.count, 2);
        assert_eq!(summary.time_fields.get(""), Some(&1));
        assert_eq!(summary.time_fields.get("effectiveTiming"), Some(&1));
        assert!(summary.extrema.is_empty());
    }

    /// Counts each time field without requiring a comparable or parseable time.
    #[test]
    fn test_time_fields_without_time_interpretation() {
        let input = "time\ttime_field\tvalue\tunit\tsource\n2025\teffectiveDateTime\t1\tkg\ta\n2025-01-02T09:00:00\teffectiveDateTime\t2\tkg\ta\n/2025-01\teffectivePeriod\t3\tkg\ta\n2025-01-02T09:00:00.000Z\teffectiveInstant\t4\tkg\ta\nnot a date\tissued\t5\tkg\ta\n";
        let summary = summarize(&mut input.as_bytes()).unwrap();
        assert_eq!(summary.count, 5);
        assert_eq!(summary.time_fields.get("effectiveDateTime"), Some(&2));
        for field in ["effectivePeriod", "effectiveInstant", "issued"] {
            assert_eq!(summary.time_fields.get(field), Some(&1), "{field}");
        }
        assert_eq!(summary.extrema.get("kg"), Some(&(1.0, 5.0)));
    }

    /// Keeps statuses without counting duplicate codes or identities.
    #[test]
    fn test_condition_records_keep_each_status() {
        let input = r#"{"resourceType":"Condition","id":"0000000000000001","code":{"coding":[{"system":"s","code":"a"},{"system":"s","code":"a"},{"system":"t","code":"a"}]},"clinicalStatus":{"coding":[{"system":"s","code":"active"},{"system":"s","code":"active"},{"system":"t","code":"active"}]},"onsetDateTime":"2030","extra":true}
{"resourceType":"Condition","id":"0000000000000002","code":{"coding":[{"system":"s","code":"a"}]},"clinicalStatus":{"coding":[{"system":"s","code":"resolved"}]},"onsetDateTime":"2020"}
{"resourceType":"Condition","id":"0000000000000003","code":{"coding":[{"system":"s","code":"a"}]}}
{"resourceType":"Condition","id":"0000000000000004"}
"#;
        let mut summary = ClinicalSummary::default();
        count_records(&mut input.as_bytes(), "Condition", false, &mut summary).unwrap();
        count_records(&mut input.as_bytes(), "Condition", false, &mut summary).unwrap();
        let records = summary.records;
        let condition = &records[&Some(("s".into(), "a".into()))];
        assert_eq!(condition.count, 3);
        assert_eq!(condition.statuses[&Some(("s".into(), "active".into()))], 1);
        assert_eq!(condition.statuses[&Some(("t".into(), "active".into()))], 1);
        assert_eq!(
            condition.statuses[&Some(("s".into(), "resolved".into()))],
            1
        );
        assert_eq!(condition.statuses[&None], 1);
        assert_eq!(records[&Some(("t".into(), "a".into()))].count, 1);
        assert_eq!(records[&None].count, 1);
        assert_eq!(records[&None].statuses[&None], 1);
    }

    /// Separates prescriptions from other types and counts each identity once.
    #[test]
    fn test_prescription_records_and_missing_codes() {
        let input = r#"{"resourceType":"MedicationRequest","id":"0000000000000001","medicationCodeableConcept":{"coding":[{"code":"a"},{"code":"a"}]},"status":"active","authoredOn":"2030","extra":true}
{"resourceType":"MedicationRequest","id":"0000000000000002","medicationCodeableConcept":{"coding":[{"code":"a"}]},"status":"completed","authoredOn":"2020"}
{"resourceType":"MedicationRequest","id":"0000000000000003","medicationCodeableConcept":{"coding":[{"code":"a"}]}}
{"resourceType":"MedicationRequest","id":"0000000000000004","medicationReference":{"entry":"1111111111111111"},"status":"active"}
{"resourceType":"Medication","id":"0000000000000005","code":{"coding":[{"code":"a"}]},"status":"active"}
{"resourceType":"MedicationAdministration","id":"0000000000000006","status":"completed"}
"#;
        let mut summary = ClinicalSummary::default();
        count_records(
            &mut input.as_bytes(),
            "MedicationRequest",
            true,
            &mut summary,
        )
        .unwrap();
        count_records(
            &mut input.as_bytes(),
            "MedicationRequest",
            true,
            &mut summary,
        )
        .unwrap();
        assert_eq!(summary.other_types["Medication"], 1);
        assert_eq!(summary.other_types["MedicationAdministration"], 1);
        let records = summary.records;
        let prescription = &records[&Some((String::new(), "a".into()))];
        assert_eq!(prescription.count, 3);
        assert_eq!(
            prescription.statuses[&Some((String::new(), "active".into()))],
            1
        );
        assert_eq!(
            prescription.statuses[&Some((String::new(), "completed".into()))],
            1
        );
        assert_eq!(prescription.statuses[&None], 1);
        assert_eq!(records[&None].count, 1);
        assert_eq!(
            records[&None].statuses[&Some((String::new(), "active".into()))],
            1
        );
    }

    /// Rejects malformed JSON and a different clinical type with specific errors.
    #[test]
    fn test_invalid_clinical_records() {
        for (input, expected) in [
            ("{", "line 1: invalid clinical JSON"),
            (
                r#"{"resourceType":"Observation"}"#,
                "line 1: clinical entry is not a Condition",
            ),
            (
                r#"{"resourceType":"Condition"}"#,
                "line 1: clinical entry has invalid identity",
            ),
            (
                r#"{"id":"0000000000000001"}"#,
                "line 1: clinical entry has no resource type",
            ),
        ] {
            let error = count_records(
                &mut input.as_bytes(),
                "Condition",
                false,
                &mut ClinicalSummary::default(),
            )
            .err()
            .unwrap();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{input}");
            assert_eq!(error.to_string(), expected, "{input}");
        }
    }

    /// Distinguishes missing headers, short rows and nonfinite numeric readings.
    #[test]
    fn test_invalid_entries_report_specific_errors() {
        for (input, expected) in [
            ("", "entries has no TSV header"),
            ("value\tunit\tsource\n", "line 1: expected one time column"),
            (
                "time\tvalue\tunit\tsource\n",
                "line 1: expected one time_field column",
            ),
            (
                "time\ttime_field\tvalue\tunit\tsource\ntime\teffectiveDateTime\t1\tkg\n",
                "line 2: short TSV row",
            ),
            (
                "time\ttime_field\tvalue\tunit\tsource\ntime\teffectiveDateTime\tNaN\tkg\ta\n",
                "line 2: numeric value is not finite",
            ),
        ] {
            let error = summarize(&mut input.as_bytes()).err().unwrap();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{input}");
            assert_eq!(error.to_string(), expected, "{input}");
        }
    }
}
