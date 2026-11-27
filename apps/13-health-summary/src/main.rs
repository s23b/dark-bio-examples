//! Summarizes recorded measurements, observations, conditions, prescriptions and ECGs.

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, ReadDir};
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};

/// Maximum report size within the Ark's 1 MiB standard output limit.
const MAX_REPORT_BYTES: usize = 1024 * 1024;
/// Maximum entries shown per list, with the remainder counted.
const MAX_ROWS: usize = 20;
/// Required kinds in report order, with names for absent views.
const KINDS: [(&str, &str); 4] = [
    ("loinc-8867-4", "Heart rate"),
    ("loinc-29463-7", "Body weight"),
    ("loinc-8480-6", "Systolic blood pressure"),
    ("loinc-8462-4", "Diastolic blood pressure"),
];

/// Prints the manifest or a complete report, returning failure on read errors.
fn main() {
    let mut args = std::env::args_os().skip(1);
    let Some(root) = args.next() else {
        print!(
            r#"manifest = 1

[app]
name = "Health Summary"
version = "0.3.0"

[reads]
paths = [
    "v1/health/kinds/loinc-8867-4",
    "v1/health/kinds/loinc-29463-7",
    "v1/health/kinds/loinc-8480-6",
    "v1/health/kinds/loinc-8462-4",
    "v1/health/clinical/Observation",
    "v1/health/clinical/Condition",
]
optional = [
    "v1/health/clinical/MedicationRequest",
    "v1/health/signals",
]

[listing]
language = "en"
icon = "📋"
summary = "Summarizes recorded measurements, conditions, prescriptions and ECG lengths."
category = "tools"
license = "BSD-3-Clause"
source = "https://github.com/dark-bio/examples/tree/main/apps/13-health-summary"
keywords = ["health records", "measurements", "observations", "ECG"]
description = '''
Reads heart rate, body weight and blood pressure records. Shows entry counts, numeric ranges by exact unit and counts of recorded time fields.

Counts observations by category and condition records by code and recorded status. Prescription records and ECG lengths appear when their optional data is available.

Statuses are as each source recorded them and may be out of date. Times are shown as supplied, without comparison or normalization. The summary does not diagnose, reconcile medications, convert units or interpret ECG waveforms.
'''

[listing.purposes]
"v1/health/kinds/loinc-8867-4" = "Count heart rate entries and time fields, and show ranges by exact unit"
"v1/health/kinds/loinc-29463-7" = "Count body weight entries and time fields, and show ranges by exact unit"
"v1/health/kinds/loinc-8480-6" = "Count systolic pressure entries and time fields, and show ranges by exact unit"
"v1/health/kinds/loinc-8462-4" = "Count diastolic pressure entries and time fields, and show ranges by exact unit"
"v1/health/clinical/Observation" = "Count recorded observations by category"
"v1/health/clinical/Condition" = "Count condition records by code and each recorded clinical status"
"v1/health/clinical/MedicationRequest" = "Optionally count prescription records by code and each recorded status"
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
    let (entries, populated) = kinds(&health.join("kinds"), &mut evidence)?;
    observations(&health.join("clinical/Observation/entries"), &mut evidence)?;
    clinical(
        &health.join("clinical/Condition/entries"),
        "Condition",
        "Recorded conditions",
        false,
        &mut evidence,
    )?;
    clinical(
        &health.join("clinical/MedicationRequest/entries"),
        "MedicationRequest",
        "Recorded prescriptions",
        true,
        &mut evidence,
    )?;
    signals(&health.join("signals"), &mut evidence)?;

    // Put the finding before its evidence, including a zero-entry finding
    let mut output = format!(
        "# Health Record Summary\n\nThe records contain {entries} measurement entries across {populated} of the 4 requested kinds.\n\n"
    );
    append(&mut output, &evidence)?;
    append(
        &mut output,
        "## Method\n\nEach measurement count includes every entry for that code. Numeric minima and maxima are grouped by the exact unit. Time fields are counted, including entries without one. Times are shown as supplied by the Ark; the app does not compare, round or convert them.\n\nEach observation counts once per distinct category coding, or as uncategorized when none is recorded. Conditions and prescriptions count once per distinct system and code in each record. Each distinct recorded status counts once for that code in that record. Missing codes and statuses are counted separately. Statuses are as each source recorded them.\n\nECG length is the number of sample rows multiplied by the period in milliseconds, divided by 1000 to give seconds.\n\n## Limitations\n\nRecorded statuses may be out of date. These counts do not establish whether a condition is active or a medication is current or being taken. Times are kept as supplied and are not compared, so the report establishes no chronology. Measurements combine sources without unit conversion or checks against reference ranges.\n\nPrescription codes come only from the recorded medication coding; medication references are not resolved. ECG length includes rows with missing or out-of-range samples. Waveforms are not interpreted. Missing data is not evidence that a measurement, condition, prescription or recording never existed. An unavailable optional view can mean access was declined or the data is absent.\n",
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

/// Lists child directories in lexical order, rejecting symlinks.
fn children(entries: ReadDir) -> io::Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for entry in entries {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            return Err(invalid("view directory contains a symlink"));
        }
        if kind.is_dir() {
            paths.push(entry.path());
        }
    }
    paths.sort();
    Ok(paths)
}

/// Counts kind entries with numeric extrema grouped by their exact unit.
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

/// Reports required kinds directly and returns entry and populated-kind counts.
fn kinds(path: &Path, output: &mut String) -> io::Result<(u64, usize)> {
    let mut total = 0;
    let mut populated = 0;
    for (code, fallback) in KINDS {
        let kind = path.join(code);
        let entries = kind.join("entries");
        let summary = match File::open(&entries) {
            Ok(file) => {
                summarize(&mut BufReader::new(file)).map_err(|error| at(&entries, error))?
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Summary::default(),
            Err(error) => return Err(at(&entries, error)),
        };
        let loinc = code.strip_prefix("loinc-").unwrap();

        // Use the supplied name when present, without requiring a nonempty value
        total += summary.count;
        populated += usize::from(summary.count > 0);
        let name = match text(&kind.join("name")) {
            Ok(name) => name,
            Err(error) if error.kind() == io::ErrorKind::NotFound => fallback.into(),
            Err(error) => return Err(error),
        };
        append(
            output,
            &format!(
                "### {}\n\nLOINC {loinc} has {} recorded entries.\n\n",
                cell(&name),
                summary.count
            ),
        )?;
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

/// Counts each observation once per category coding, retaining uncategorized rows.
fn observations(path: &Path, output: &mut String) -> io::Result<()> {
    let mut categories = BTreeMap::<String, u64>::new();
    let result = lines(path, |line| {
        let entry: Value =
            serde_json::from_str(line).map_err(|_| invalid("invalid Observation JSON"))?;
        if entry["resourceType"] != "Observation" {
            return Err(invalid("clinical entry is not an Observation"));
        }
        let mut distinct = BTreeSet::new();
        if let Some(values) = entry["category"].as_array() {
            for category in values {
                if let Some(codings) = category["coding"].as_array() {
                    for coding in codings {
                        if let Some(code) = coding["code"].as_str() {
                            let system = coding["system"].as_str().unwrap_or("unspecified");
                            let name = if system
                                == "http://terminology.hl7.org/CodeSystem/observation-category"
                            {
                                code.to_owned()
                            } else {
                                format!("{system} {code}")
                            };
                            distinct.insert(name);
                        }
                    }
                }
            }
        }
        if distinct.is_empty() {
            distinct.insert("Uncategorized".into());
        }
        for name in distinct {
            *categories.entry(name).or_default() += 1;
        }
        Ok(())
    });
    if let Err(error) = result
        && error.kind() != io::ErrorKind::NotFound
    {
        return Err(error);
    }

    // A record with several categories contributes once to each category
    append(
        output,
        "### Observations by category\n\nAn observation can appear in several categories.\n\n",
    )?;
    let mut rows = Vec::new();
    if categories.is_empty() {
        rows.push(["No data".into(), "0".into()]);
    }
    for (name, count) in categories.iter().take(MAX_ROWS) {
        rows.push([cell(name), count.to_string()]);
    }
    table(output, ["Category", "Observations"], &rows)?;
    omitted(output, categories.len(), "categories")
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
fn count_records(
    reader: &mut impl BufRead,
    resource_type: &str,
) -> io::Result<BTreeMap<Option<Coding>, Records>> {
    let mut records = BTreeMap::<Option<Coding>, Records>::new();
    scan(reader, |line| {
        let entry: Value =
            serde_json::from_str(line).map_err(|_| invalid("invalid clinical JSON"))?;
        if entry["resourceType"] != resource_type {
            return Err(invalid(format!("clinical entry is not a {resource_type}")));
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
            let record = records.entry(code).or_default();
            record.count += 1;
            for status in &statuses {
                *record.statuses.entry(status.clone()).or_default() += 1;
            }
        }
        Ok(())
    })?;
    Ok(records)
}

/// Labels a coding while retaining unfamiliar systems and unspecified systems.
fn coding_label(coding: &Coding, status: bool) -> String {
    let (system, code) = coding;
    let label = match system.as_str() {
        "http://snomed.info/sct" => "SNOMED CT",
        "http://www.nlm.nih.gov/research/umls/rxnorm" => "RxNorm",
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
    output: &mut String,
) -> io::Result<()> {
    append(output, &format!("### {title}\n\n"))?;
    let file = match File::open(path) {
        Ok(file) => file,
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
    let records =
        count_records(&mut BufReader::new(file), resource_type).map_err(|error| at(path, error))?;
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
    let recordings = children(entries).map_err(|error| at(path, error))?;
    if recordings.is_empty() {
        append(output, "No data.\n\n")?;
        return Ok(());
    }
    for (index, recording) in recordings.iter().enumerate() {
        let info_path = recording.join("info");
        let info: Value = serde_json::from_str(&text(&info_path)?)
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
        lines(&recording.join("samples"), |line| {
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
        })?;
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
        if index < MAX_ROWS {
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
    }
    omitted(output, recordings.len(), "recordings")
}

/// Parsing checks using invented records independent of the fixture layout.
#[cfg(test)]
mod tests {
    use super::*;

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

    /// Keeps conflicting statuses and missing fields without counting duplicate codes.
    #[test]
    fn test_condition_records_keep_each_status() {
        let input = r#"{"resourceType":"Condition","code":{"coding":[{"system":"s","code":"a"},{"system":"s","code":"a"},{"system":"t","code":"a"}]},"clinicalStatus":{"coding":[{"system":"s","code":"active"},{"system":"s","code":"active"},{"system":"t","code":"active"}]},"onsetDateTime":"2030","extra":true}
{"resourceType":"Condition","code":{"coding":[{"system":"s","code":"a"}]},"clinicalStatus":{"coding":[{"system":"s","code":"resolved"}]},"onsetDateTime":"2020"}
{"resourceType":"Condition","code":{"coding":[{"system":"s","code":"a"}]}}
{"resourceType":"Condition"}
"#;
        let records = count_records(&mut input.as_bytes(), "Condition").unwrap();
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

    /// Counts prescription strings and leaves reference-only medication codes absent.
    #[test]
    fn test_prescription_records_and_missing_codes() {
        let input = r#"{"resourceType":"MedicationRequest","medicationCodeableConcept":{"coding":[{"code":"a"},{"code":"a"}]},"status":"active","authoredOn":"2030","extra":true}
{"resourceType":"MedicationRequest","medicationCodeableConcept":{"coding":[{"code":"a"}]},"status":"completed","authoredOn":"2020"}
{"resourceType":"MedicationRequest","medicationCodeableConcept":{"coding":[{"code":"a"}]}}
{"resourceType":"MedicationRequest","medicationReference":{"entry":"1111111111111111"},"status":"active"}
"#;
        let records = count_records(&mut input.as_bytes(), "MedicationRequest").unwrap();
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
        ] {
            let error = count_records(&mut input.as_bytes(), "Condition")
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
