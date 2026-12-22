# Fixtures

These files stand in for what an Ark mounts, so `make run` works without one.
The default root models one invented genome on GRCh38.p14 and invented health
records. Its 37-record small variant file agrees with every rsID, gene and
region answer beside it. The genotypes, copy numbers and structural variant
calls are made up, while the coordinates, reference alleles and sequences
are public data.

## Roots

| Root | Used by | What it models |
| :-- | :-- | :-- |
| `fixtures` | every app | typical calls, including phased, haploid and reference calls, no copies of UGT2B17, the ACE insertion on both copies, and the health records below |
| `fixtures/no-call` | the rsID, copy number and structural apps | a no-call, `./.`, at every panel variant, a copy number segment without a count, and the ACE insertion with a copy uncalled |
| `fixtures/unanswered` | the rsID apps | no genotypes at the panel variants, as at reference sites in a variants-only call file, and no copy number or structural variant upload, so the `07` and `08` apps never start |

The rsID apps are `02-permissions`, the cilantro apps, `11-fortune-cookie`,
`12-pigment-variants` and the composed `12-eye-color`. The copy number apps
are the `07` ones, and the structural apps the `08` ones.
Pick a root with `FIXTURES`:

```sh
make run APP=04-cilantro-mini-rust FIXTURES=fixtures/no-call
```

The two smaller roots hold only the data those apps need, plus the reference
build they name coordinates on, so any other app stops at its missing grants
there.

## Health records

`v1/conditions`, `v1/medications`, `v1/measurements` and `v1/signals` hold
handwritten, invented records for [13-health-summary](../apps/13-health-summary)
at their paths in health tree version 3.0.0. Groups are plain directories.
Each entry has its `name` and a `codes` file with system and code columns.
The medication fixtures keep the RxNorm codes and omit the larger sets of
equivalent NDC codes. These are small examples of the file format, not a
complete code reference.
Entry ids come from names; when two items with the same name meet in a group,
both ids end with their code. Apps use canonical paths supplied by the Ark.

The four measurement entries are `measurements/general-heart-rate/heart-rate`,
`measurements/general-body-weight/body-weight`,
`measurements/general-blood-pressure/systolic-blood-pressure` and
`measurements/general-blood-pressure/diastolic-blood-pressure`. Each entry's
`codes` lists all equivalent LOINC codes. The entries contain 10 readings from
two opaque sources. A reading does not identify its individual code.
Recorded times include a full timestamp with a zone and fractional seconds,
a date, a timestamp without a zone and a period with month precision.
The rows follow appearance order, without sorting by time. Systolic pressure
uses `effectiveInstant` and `issued`; diastolic pressure includes
`effectiveTiming` and no time field. Body weight uses kilograms and pounds;
blood pressure uses `mm[Hg]`.

Five Condition records use SNOMED CT codes `195967001` (Asthma), `59621000`
(Essential hypertension) and `233678006` (Childhood asthma). Three Asthma
records carry `active`, `resolved` and no `clinicalStatus`; the hypertension
record carries `active`. Another active record carries both Asthma and
Childhood asthma codes. It appears in both entries with identity
`5555555555555555`, so each code counts it once. Acute bronchitis
(`10509002`) has no records, so its entry is omitted from the fixture group.
Under `v1/conditions`, hypertension is in
`disorder-of-cardiovascular-system`; the other entries are in
`disorder-of-respiratory-system`. Condition groups follow SNOMED CT concepts
for SNOMED CT codes and the official chapters for ICD codes.
Two further Condition records appear in `conditions/unrecognized`. One has
the invented code `urn:example:conditions` / `unknown-condition` and recorded
status `active`; the other has neither a code nor a status. The empty `other`
child group is listed in `directories`.

Four MedicationRequest records use RxNorm codes `866924` (Metoprolol tartrate
25 MG oral tablet) and `312961` (Simvastatin 20 MG oral tablet). Simvastatin's
entry covers RxNorm `104491` and `312961`, in that order. Two Metoprolol records
carry `active`, one carries `completed`, and the Simvastatin record has no
`status`. A Medication record for Ticagrelor 90 MG oral tablet
(`1116635`) exercises the separate count of other resource types. Its entry
name is "Ticagrelor 90 MG oral tablet (medication record)". Prescription
entries use the plain medication name; administration names end in " (given)".
Under `v1/medications`, the groups follow ATC. Metoprolol is in
`cardiovascular-system/beta-blocking-agents`, Simvastatin in
`cardiovascular-system/lipid-modifying-agents`, and Ticagrelor in
`blood-and-blood-forming-organs/antithrombotic-agents`.
Two further MedicationRequest records appear in `medications/unrecognized`.
One has the invented code `urn:example:medications` / `unknown-medication`
and recorded status `active`. The other has an opaque medication reference,
no coding, and recorded status `completed`. These are recorded statuses,
not claims about present health or medication use. Clinical codings contain
system URIs and codes, without display names or narrative. Both Unrecognized
entries are sensitive and are included by the app's group grants.

Two short ECGs have 3 channels over 4 sample rows at 10ms intervals, and
1 channel over 3 sample rows at 2ms intervals. One sample uses the `E` error
marker. Their reported lengths are 0.04s and 0.006s. These samples are
invented numbers, not physiological waveforms.
Both recordings appear under `signals/other/ecg-recording`, whose codes are
LOINC `11524-6`, SNOMED CT `29303009` and MDC `131328`, in that order.
The 3-channel recording also appears under `signals/other/ecg-lead-i`, with
identity `7777777777777777` in each entry. The 1-channel recording has
identity `8888888888888888`.
The report counts each identity once.

The default root supplies all required and optional health grants.
`OPTIONAL=off` leaves prescriptions and ECGs unmounted. The `no-call` and
`unanswered` roots contain no health paths, so the runner stops at a missing
required grant before this app's processing pass.

On an Ark, groups list their child groups and only populated entries.
Other valid entries can still be opened directly by path. A readings entry
without data has a header-only `entries`, a records entry has empty
`records`, and a signals entry lists no recordings. The app reports no data
for these and for absent files. Plain fixture directories cannot hide entries
from listings while allowing direct reads. The local runner also rejects a
missing required directory, so keep its metadata when modeling an empty
direct grant. Omit unpopulated entries when modeling a group listing.

Health value files hold exactly their value with no trailing newline,
including `name` and a signal's `info`. The `codes` file has one
`system<TAB>code` row per code, with a newline after each. Unrecognized lists
the distinct recorded codes, or has an empty `codes` file without any codes.
Readings entries add `entries`, records entries add `records`, and signals
entries add recording directories containing `info` and `samples`.

Measurement TSV keeps one newline after the header and each row. Clinical
NDJSON and signal sample TSV keep one newline after each row. Measurement
TSV uses `time`, `time_field`, `value`, `unit`, `source` in that order.
A period uses `start/end`, and missing cells stay empty. Signal JSON uses
`period` in milliseconds. The
[health path guide](../docs/03-data-paths.md#health-records) describes these
formats. Measurements, dates, source identifiers and recording identifiers
are invented. Code identifiers and unit spellings follow the interface.

### LOINC content

The fixtures contain these LOINC codes and their official names.

| Code    | Official name                                                  |
| ------- | -------------------------------------------------------------- |
| 76477-9 | Heart rate by Noninvasive                                      |
| 8867-4  | Heart rate                                                     |
| 89271-1 | Heart rate --during apnea                                      |
| 89291-9 | Heart rate --W pain                                            |
| 29463-7 | Body weight                                                    |
| 3141-9  | Body weight Measured                                           |
| 3142-7  | Body weight Stated                                             |
| 8335-2  | Body weight Estimated                                          |
| 75997-7 | Systolic blood pressure by Continuous non-invasive monitoring  |
| 76215-3 | Invasive Systolic blood pressure                               |
| 76534-7 | Systolic blood pressure by Noninvasive                         |
| 8479-8  | Systolic blood pressure by palpation                           |
| 8480-6  | Systolic blood pressure                                        |
| 75995-1 | Diastolic blood pressure by Continuous non-invasive monitoring |
| 76213-8 | Invasive Diastolic blood pressure                              |
| 76535-4 | Diastolic blood pressure by Noninvasive                        |
| 8462-4  | Diastolic blood pressure                                       |
| 11524-6 | EKG study                                                      |

This material contains content from LOINC (http://loinc.org). LOINC is copyright © Regenstrief Institute, Inc. and the Logical Observation Identifiers Names and Codes (LOINC) Committee and is available at no cost under the license at http://loinc.org/license. LOINC® is a registered United States trademark of Regenstrief Institute, Inc.

## Eye color panel

The six invented genotypes below give the original IrisPlex model a 94.634%
blue probability, 3.525% intermediate and 1.840% brown. Coordinates and
reference bases come from dbSNP's GRCh38.p14 placement, checked on 2026-10-27.
Positions are 1-based, in bases, and alleles use the forward strand.

| Variant | Gene | Position on GRCh38.p14 | Reference | Genotype |
| :-- | :-- | :-- | :-- | :-- |
| rs12913832 | *HERC2* | chr15:28120472 | A | G/G |
| rs1800407 | *OCA2* | chr15:27985172 | C | C/C |
| rs12896399 | *SLC24A4* | chr14:92307319 | G | T/T |
| rs16891982 | *SLC45A2* | chr5:33951588 | C | G/G |
| rs1393350 | *TYR* | chr11:89277878 | G | G/G |
| rs12203592 | *IRF4* | chr6:396321 | C | C/C |

Each has a matching record in the small variant file, including the three
reference genotypes. The `no-call` root gives all six `./.`, and `unanswered`
omits their genotype files. Both keep their coordinates and reference bases.
The composed report gives no estimate for either root. The model's standalone
sample input holds the default genotypes, independent of the fixture root.

The [model README](../apps/12-eye-color-model) gives the coefficients and
their source. The [gatherer README](../apps/12-pigment-variants) describes
the text passed to it.

## Editing them

Keep every file exactly as an Ark would serve it.

- A file holds only its value, with no trailing newline. Leave a file out to
  model an absent answer, and never leave one empty, except for health files
  whose formats above define empty contents.
- `files/reference-genome/build` names the assembly.
- A `reference` holds exactly end - start + 1 forward-strand bases, with repeats
  in lowercase.
- `changes` holds one directory per alternate allele the genome carries, named
  after the span it changes. That's why the mitochondrial no-call at position
  16519 has none.
- Git can't store an empty directory, so each root lists its empty `changes`,
  `copies` and `datasets` folders in its `directories` file, and `make run`
  creates them.
- A place holds only the leaves an app reads, so UGT2B17 and the ACE window
  have no `reference`.
- `files/small-variants/vcf` is ordinary VCF text and keeps its newlines. Keep
  it in agreement with the files beside it.

## Sources

- The rsID placements on GRCh38 come from the
  [NCBI Variation API](https://api.ncbi.nlm.nih.gov/variation/v0/refsnp/72921001),
  queried for each identifier.
- The eye color panel uses dbSNP records
  [rs12913832](https://api.ncbi.nlm.nih.gov/variation/v0/refsnp/12913832),
  [rs1800407](https://api.ncbi.nlm.nih.gov/variation/v0/refsnp/1800407),
  [rs12896399](https://api.ncbi.nlm.nih.gov/variation/v0/refsnp/12896399),
  [rs16891982](https://api.ncbi.nlm.nih.gov/variation/v0/refsnp/16891982),
  [rs1393350](https://api.ncbi.nlm.nih.gov/variation/v0/refsnp/1393350) and
  [rs12203592](https://api.ncbi.nlm.nih.gov/variation/v0/refsnp/12203592).
- The TAS2R38 sequence comes from
  [UCSC](https://api.genome.ucsc.edu/getData/sequence?genome=hg38;chrom=chr7;start=141972630;end=141973773).
- The mitochondrial sequence comes from
  [UCSC](https://api.genome.ucsc.edu/getData/sequence?genome=hg38;chrom=chrM;start=0;end=16569).
- The chr1 reference bases in the call file come from
  [UCSC](https://api.genome.ucsc.edu/getData/sequence?genome=hg38;chrom=chr1;start=100000;end=101800).
- The UGT2B17 coordinates come from NCBI's
  [GRCh38.p14 annotation](https://www.ncbi.nlm.nih.gov/datasets/genome/GCF_000001405.40/).
  Its copy number segment is the deletion DRAGEN 4.4.7 calls over the gene in
  the 1000 Genomes samples.
- The ACE insertion's anchor and bases come from DRAGEN 4.4.7's structural
  variant calls for the 1000 Genomes samples, where 148 of the 150 carriers
  share one insertion.

UCSC counts from zero with an exclusive end, while the fixtures use 1-based,
inclusive coordinates. The other sources were checked on 2026-09-15, and the
copy number and structural ones on 2026-10-19.
[docs/05-running.md](../docs/05-running.md) lists what local runs can't
reproduce.
