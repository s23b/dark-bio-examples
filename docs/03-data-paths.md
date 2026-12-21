# Data paths

An app reads the owner's data as plain, read-only files, with ordinary opens,
reads and directory listings. There's no query language and no API. This page
explains the tree and the rules every path follows. For the exact contract of
each path, ask the Ark itself:

```sh
ark data paths          # the tree, with grant and availability marks
ark data paths --json   # every path with its description, format and examples
```

The JSON reply is the reference to build against. Each entry carries:

- `path`, spelled the way a manifest names it
- `directory` and `grantable`
- `available`, whether the data the path needs is on this Ark now
- `description`, what it holds, when it is absent and when reading it fails
- `format`, the file's exact contents or what the directory lists
- `examples`, sample values with the most typical first

A path with a placeholder, such as `<gene>`, describes every value that fills it.

## The tree

```text
v1/genome/ +
  positions/ +                one position
    <chr>/ +
      length
      <pos>/ +
        reference
        genotype
        changes/
        copies/
  genes/ +                    one gene, by symbol
    <gene>/ +
      chromosome
      start
      end
      strand
      biotype
      reference
      changes/
      copies/
      positions/<pos>/        unlisted, a site inside the gene
  regions/ +                  any interval
    <chr>/ +
      length
      <start>-<end>/ +
        reference
        changes/
        copies/
        positions/<pos>/      unlisted, a site inside the interval
  rsids/ +                    one variant, by dbSNP identifier
    <rsid>/ +
      chromosome
      position
      end
      reference
      genotype
      changes/
      copies/
  datasets/ +                 which datasets are uploaded
    <name>/ +                 one empty folder per uploaded dataset
  files/
    small-variants/ +         the stored files, each its own grant
    structural-variants/ +
    copy-number-variants/ +
    reference-genome/ +
    gene-annotations/ +
```

`+` marks a directory a manifest may grant. The four places, `positions`,
`genes`, `regions` and `rsids`, answer everything known about a spot in the
genome, whichever file it came from. A place is usually what an app wants,
since it hands back small values instead of a file format to parse.

Every place holds the same two folders:

- `changes/` lists the alternate alleles the owner carries that reach the
  place, from the small variants and the structural variants alike.
- `copies/` lists the copy number segments that reach it.

A gene and an interval also hold every position inside them, under
`positions/<pos>/`, with the same leaves as a position of their own. These
aren't listed, so address them directly.

`datasets/` holds one empty folder per uploaded dataset, such as
`small-variants`, so an app can tell an empty answer from data the owner never
uploaded. Each folder is a public grant of its own, and granting one makes the
Ark refuse to run the app until that dataset is there. `files/` holds the stored files with their indexes, under the same
names, for an app that needs a whole file.

## Rules every path follows

- **Coordinates** are 1-based and inclusive, on the assembly named in
  `v1/genome/files/reference-genome/build`, such as `GRCh38.p14`. The main
  chromosomes are spelled `chr1` to `chr22`, `chrX`, `chrY` and `chrM`,
  exactly.
- **A file holds exactly its value**, with no trailing newline. An empty value,
  such as a gene without a biotype, is absent rather than an empty file.
  Health record files use the line and empty-file rules below.
- **Absent means no answer.** Opening a path that has no answer fails with "not
  found" (ENOENT). That's an ordinary outcome for an app to report.
- **Other errors mean the data couldn't be read.** Damaged stored data and
  malformed genotypes fail with an I/O error (EIO). An app should stop and say
  so, never treat it as absence.
- **Big sets aren't listed.** There are billions of positions, intervals and
  variants, so address them directly. `positions/<chr>/` and `regions/<chr>/`
  list only `length`, `genes/` lists every symbol, and `rsids/` lists nothing.
  Every position from 1 to its chromosome's length exists.
- **`changes` has limits.** Listing a place's `changes`, or looking up an entry
  in it, fails with "file too large" (EFBIG) when the place spans more than
  4000000 bases or holds more than 16384 entries. Split the interval and try
  again.
- **References stream.** A gene's or an interval's `reference` holds exactly
  end - start + 1 bases, so its size is its length, and byte offset i is
  position start + i. Repeats are soft-masked in lowercase. Read long ones as
  streams, since an app has 128 MiB of memory.
- **Stored files are big.** `files/small-variants/vcf` and
  `files/reference-genome/fa` are decompressed on read and run to gigabytes, so
  read them line by line.
- **Public grants never reach the owner.** `datasets` and its folders,
  `files/reference-genome` and `files/gene-annotations` say nothing about the
  owner's DNA, so the approval doesn't list them.
- **`available`** means the data a path needs is on the Ark, not that every
  gene or position has an answer.

## Changes

Each entry under `changes/` is one alternate allele the owner carries, named
`<start>-<end>` after the bases it changes. A change reaches a place when the
bases it changes overlap it, widened by any confidence intervals the caller
gave. So a large deletion lists under every position it may cover, under the
same name everywhere. Entries sharing a span on a chromosome add `-2`, `-3`
and so on.

An entry's leaves, each present only when it has a value:

- `type` is the kind of change: `SNV`, `MNV`, `DEL`, `INS` or `DELINS` for a
  spelled-out allele, the symbol for a symbolic one such as `DUP:TANDEM`, and
  `BND` for a breakend.
- `bases` are the bases that replace the changed span, after any padding base.
- `carried` is how many of the genotype's copies carry the allele, and
  `uncalled` how many have no call.
- `dataset` is the file it comes from, `small-variants` or
  `structural-variants`.
- `copy` and `phase-set` place a phased call's copies.
- `failed` lists the filters the record failed, and `imprecise` marks a call
  the caller flagged as imprecise.
- `start-range` and `end-range` give the possible first and last changed base.
- `id` is the record's ID, such as an rsID, and `length` a symbolic
  insertion's length.
- `count`, `evidence` and `event` carry the record's copy number, evidence
  and event.
- `mate`, `mate-id`, `joins` and `mate-joins` describe a breakend's join.

## Copies

Each entry under `copies/` is one copy number segment that reaches the place,
named `<start>-<end>` after its span, normal ones included. Its `count` is the
total copy number over the segment, `failed` lists the filters it failed, and
`start-range` and `end-range` give its uncertain edges. A count never says
gain or loss by itself, since what is normal depends on the chromosome and the
person's sex. `copies/` is empty while no copy number file is uploaded.

## Genotypes

A `genotype` file holds the genotype of the call file's first sample at one
position.

- There is one allele per copy, so a haploid call, such as on chrM, reads `G`.
- `/` joins unphased copies and `|` phased ones, possibly mixed, and a leading
  phase marker is kept, as in `A/G`, `A|G` and `|A|G`.
- A missing allele stays a dot, as in `./.` or `A/.`. A bare `.` leaves the
  number of copies unknown.
- Inside a reference block, each reference allele reads as the reference base,
  as in `C/C`.
- Inside a longer reference allele, each copy reads its letter at that
  position, or `*` where it has none.
- A deletion covering the position, from either variant file, turns each copy
  it removes into `*`, as in `T/*`. When the deletion sits in the call's own
  phase set, the copies keep their order and `|`, as in `T|*`.
- At a record's start, alleles read as written, so multi-base, `*` and symbolic
  alleles such as `<DEL>` appear.

Symbolic and breakend alleles can contain `/` or `|` themselves. Split a
genotype only outside matching angle brackets, and outside a breakend's mate
position between two `[` or two `]` characters.

A genotype is absent when no record covers its position, which in a
variants-only call file includes most reference sites. It's also absent when
the record has no genotype, when several records start at the position, inside
a symbolic allele or a replacement of a different length, and when overlapping
deletions leave the copies unsettled. **Absence never means homozygous
reference.**

## Genes and variants at several places

A gene symbol or an rsID can sit at more than one place in the genome.
Duplicate placements count once. Copies on alternate contigs give way to one on
a main chromosome, and partial gene copies give way to a complete one. A copy
on chrX and one on chrY inside the same pseudoautosomal region count as the
chrX copy, and while the calls cover the chrY side, its answers read absent.

Anything still left at several places lists nothing. Read each place through
`positions/` or `regions/` instead.

## Health records

[13-health-summary](../apps/13-health-summary) reads the following health
paths in tree version 2.1. A `+` marks a grantable directory.

```text
v1/health/ +
  measurements/ +
    general-heart-rate/ +
      heart-rate/ +
    general-blood-pressure/ +
      systolic-blood-pressure/ +
      diastolic-blood-pressure/ +
    general-body-weight/ +
      body-weight/ +
  clinical-records/ +
    conditions/ +
      disorder-of-cardiovascular-system/ +
      disorder-of-respiratory-system/ +
      unrecognized/ +
    medications/ +
      blood-and-blood-forming-organs/ +
        antithrombotic-agents/ +
      cardiovascular-system/ +
        beta-blocking-agents/ +
        lipid-modifying-agents/ +
      unrecognized/ +
  signals/ +
    other/ +
      ecg-recording/ +
      ecg-lead-i/ +
```

The app requires the four measurement entries for heart rate, systolic and
diastolic blood pressure, and body weight. It also requires the
`v1/health/clinical-records/conditions` group. The
`v1/health/clinical-records/medications` and `v1/health/signals` groups are
optional.

Measurement groups follow LOINC, and medication groups follow ATC. Condition
groups follow SNOMED CT concepts for SNOMED CT codes and the official chapters
for ICD codes. The sketch shows the groups used by the fixtures; group grants
include all their descendants.

`v1/health` holds groups. Each group lists its child groups and only the
entries that hold the owner's records. Groups have no files of their own.
Every other valid entry can still be opened directly by path and read as
empty. An app asking for one measurement grants its entry directly; it does
not need to find the entry in a listing first.

Entry ids are readable, kebab-case names. When two items with the same name
meet in a group, both ids end with their code. Copy canonical paths from the
Ark's path reference rather than deriving them from names or codes. The
reference describes groups and shared entry patterns; a group listing shows
which entries hold records. A grant can name a group or entry and includes
everything below it. Grant the narrowest paths that answer the question.

An entry lists `name` and `codes`. `name` is its display name, with no
trailing newline. `codes` is UTF-8 TSV without a header, with one
`system<TAB>code` row per code and a newline after every row. A measurement
entry covers every equivalent LOINC code. Heart rate's `codes` contains:

```text
http://loinc.org	76477-9
http://loinc.org	8867-4
http://loinc.org	89271-1
http://loinc.org	89291-9
```

ECG recording holds LOINC `11524-6`, SNOMED CT `29303009` and IEEE 11073 MDC
`131328`.

A readings entry also lists `entries`, a records entry lists `records`,
and a signals entry lists recording directories. Apps walking a group
identify entries by the presence of the `codes` file, even when it is empty,
and sort child names before descending.

Each records area has a sensitive entry named `unrecognized`. It holds
records whose codes are all unknown, including records without codes. Its
`name` is `Unrecognized`; its `codes` lists distinct recorded system and code
pairs, or is empty when there are none. A record with any known code appears
under that code's entry instead. Group grants covering Unrecognized include
these sensitive records, so an app must include them when summarizing the
group. Measurements and signals have no Unrecognized entry.

An entry without the owner's data is omitted from its group's listing but
still lists its files when opened directly. Its `entries` holds only the
header, its `records` is empty, or it lists no recordings. These all mean no
data. Treat an absent file as no data too; other read errors are failures.
An absent optional group does not distinguish a declined grant from missing
data. The local runner requires a fixture directory for every required grant.

One record can appear under several entries, one for each of its known codes.
Its `id` stays the same in each copy. Count each identity once when walking a
group, including when collecting recordings.

### Health tree version

The health tree is the public list of groups and entries under `v1/health`.
The owner installs it on the Ark and updates it independently of the firmware.
Apps rely on the installed version, which stays fixed while an app runs.

Any path equal to `v1/health` or below it, in `paths` or `optional`, requires
`health` in `[reads]`:

```toml
[reads]
health = "2.0"
paths = ["v1/health/clinical-records/conditions"]
```

The string contains two decimal numbers, `major.minor`, without leading zeros.
The installed tree must have the same major version and at least the requested
minor version. A missing or malformed `health`, or specifying it without any
health path, makes the app unsupported before the owner is asked. Optional
paths count even when the owner declines them. The local runner knows tree
version 2.1 and applies the same version rule.

With no installed tree, or one that does not satisfy the manifest, the Ark
refuses to run the app before asking the owner. The owner installs or updates
the tree and runs the app again. An app cannot detect or handle this refusal
itself.

In development builds of the CLI with development firmware,
`ark health tree status` shows the installed version and
`ark health tree update FILE` installs a tree.

### Measurements

A readings entry's `entries` is UTF-8 TSV with this header:

```text
time	time_field	value	unit	source
```

The five fields are separated by tabs, with one newline after the header
and each row. A row does not identify which of the entry's codes it carries.
`time` keeps the recorded precision and zone, or absence of a zone.
`time_field` identifies the selected field, using this preference:

| Field               | Time cell                                    |
| ------------------- | -------------------------------------------- |
| `effectiveDateTime` | Recorded string, including partial dates     |
| `effectivePeriod`   | Recorded `start/end`, with absent ends empty |
| `effectiveInstant`  | Recorded string                              |
| `issued`            | Recorded string                              |
| `effectiveTiming`   | Empty; no time is derived from the schedule  |
| None                | Empty; the `time_field` cell is empty too    |

For example, times can be `2025-01-02T08:00:00.1200+02:00`, `2025-01-01`
or `2025-01/2025-02`. Readings do not compare, round or convert these
times. Sampled readings repeat the resource's recorded time rather than
deriving a time for each sample. Control characters in cells become spaces.

`value` is a number, code, text result or status. `unit` is the exact
recorded unit, empty when absent. `source` is an opaque identifier. Rows
follow import receipt order, oldest first, then resource position, then
component and sample order. A superseded resource appears at its retained
copy's position. This is order of appearance, not a chronology of readings.

A matching resource without readings still has an `entries` header. The app
reports entry counts, numeric ranges per exact unit and counts of each time
field, including none. It makes no first, last or latest selection.

### Clinical records

A records entry's `records` is UTF-8 NDJSON, one JSON object per row with a
newline after each row. The file is empty without matching records.
Each object has a `resourceType` and an `id` of 16 lowercase hexadecimal digits.
It contains selected structured FHIR fields, not a complete resource.
Extra fields may appear and fields may be
missing. Codings retain `system`, `version` and `code` when recorded, without
display strings or narrative text. References carry an `entry` or `opaque`
identity, without the original reference or display text.

- Condition records carry `code.coding[]` and
  `clinicalStatus.coding[]`. Both contain coding objects, rather than a
  status string. Optional fields include `verificationStatus`, `category`,
  `severity`, `bodySite`, onset and abatement values, and `recordedDate`.
- MedicationRequest records carry `medicationCodeableConcept.coding[]`
  and a string `status`. Other fields include `intent`, `statusReason`,
  `authoredOn` and structured `dosageInstruction`. A medication may instead
  have a `medicationReference`; the app does not resolve that reference.
- The medications group also contains other resource types, such as
  `Medication` and `MedicationAdministration`. The app counts these by
  `resourceType` in one line and excludes them from prescription counts.

Medication entry names identify the record type. Prescriptions use the plain
name, administrations end in " (given)", and Medication resources end in
" (medication record)".

The app walks all listed entries of each granted group, including
`unrecognized`, and keeps each `id` once.
It groups conditions and prescriptions by exact system and code. It
counts each code once per record, with a count for each distinct recorded
status and for missing statuses. Unfamiliar codes retain their recorded
system and code. Missing codes are counted separately.
Statuses are as each source recorded them and may be out of date. These
counts do not establish whether a condition is active or a medication is
current or being taken.

Apps must not compare, round or convert recorded times to infer chronology
or a current status. The ECG files below expose a UTC start. The summary
does not use row order to select records and prints supplied times unchanged.

### ECG recordings

The app walks the `v1/health/signals` group. Its `other/ecg-recording` entry
holds LOINC `11524-6`, SNOMED CT `29303009` and MDC `131328`;
`other/ecg-lead-i` holds MDC `131329`.
Each signals entry lists one directory per recording, named with 16 lowercase
hexadecimal digits, beside `name` and `codes`. A recording directory holds
`info` and `samples`.
The same recording can appear under several entries with the same identity;
the app reports it once. `info` holds one UTF-8 JSON object with no trailing
newline. Its fields are `system`, `code`, `start`, `period`, `channels`, `unit` and
`sample_count`. `start` is a UTC timestamp or `null`; `period` is the
interval in milliseconds between sample rows; `sample_count` counts rows,
not individual channel values.

`samples` is UTF-8 TSV without a header, with one row per sample instant
and one column per channel. Values are already in physical units. The FHIR
markers `E`, `L` and `U` represent an error, a value below a limit and a
value above a limit. There is one newline after each row.

`info` and `samples` are absent without a supported recording. The app
checks the row and channel counts and computes length as
`sample_count * period / 1000` seconds. It includes marker rows in that
length and does not interpret the waveform.
