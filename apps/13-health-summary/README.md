# 13 - health-summary

Counts recorded heart rate, body weight and blood pressure entries, with
numeric ranges per exact unit and counts of each recorded time field.
Each measurement lists the codes its entry covers, read from `codes`.
Readings do not identify their individual codes. An absent or empty `codes`
file leaves the count alone.
It walks the health tree's conditions group and counts records by code and
each recorded status. Optional groups add prescription records and ECG lengths.
Records and recordings under several entries count once by identity.
Other medication resource types are counted separately from prescriptions.
Unrecognized records keep their recorded codes; missing codes count separately.

Statuses are as each source recorded them and may be out of date. The app
does not determine whether a condition is active or a medication is current.
Times are shown as supplied by the Ark, without comparison, rounding or
conversion. Different units remain separate.

## Build and run

```sh
make run APP=13-health-summary
make run APP=13-health-summary OPTIONAL=off
make run APP=13-health-summary FIXTURES=fixtures/no-call
make run APP=13-health-summary FIXTURES=fixtures/unanswered
```

Health Summary 1.0.0 declares `[reads] health = "2.0"` because it needs only
2.0 paths and formats. The tree installed on the owner's Ark must have major
version 2 and minor version 0 or later. Its four required measurement grants
are:

- `v1/health/measurements/general-heart-rate/heart-rate`
- `v1/health/measurements/general-body-weight/body-weight`
- `v1/health/measurements/general-blood-pressure/systolic-blood-pressure`
- `v1/health/measurements/general-blood-pressure/diastolic-blood-pressure`

The `clinical-records/conditions` group is required.
`clinical-records/medications` and `signals` are optional.
Condition groups follow SNOMED CT concepts for SNOMED CT codes and the official
chapters for ICD codes. Medication groups follow ATC.
A group lists its child groups and only entries holding the owner's records.
The app walks those directories in sorted order. A directory listing the
`codes` file is an entry, even when that file is empty. The four measurement
entries are read directly by path, whether or not a group would list them.
An empty entry produces a no-data finding.

Entry ids come from names. When two items with the same name meet in a group,
both ids end with their code. Apps use canonical paths supplied by the Ark
rather than build paths from names or codes. The `codes` file has one system
and code per TSV row, and an entry may carry several equivalent codes.

A group grant includes all its descendants, including the sensitive
`unrecognized` entry in each records area. Records whose codes are all unknown,
or which have no codes, appear there. The app includes them in its counts.

Prescription entries use the plain medication name. Administration names
end in " (given)", and Medication resource names end in " (medication record)".
Both fixture ECGs appear under `signals/other/ecg-recording`; the 3-channel
recording also appears under `signals/other/ecg-lead-i` and counts once.

The default root supplies all seven grants. Both smaller roots lack the
required health paths, so the local runner stops before processing there.
The [fixture guide](../../fixtures/README.md#health-records) describes the
invented records, and [health data paths](../../docs/03-data-paths.md#health-records)
documents their formats and absence rules.
