# 13 - health-summary

Counts recorded heart rate, body weight and blood pressure entries, with
numeric ranges per exact unit and counts of each recorded time field.
It walks the health tree's conditions group and counts records by code and
each recorded status. Optional groups add prescription records and ECG lengths.
Records and recordings under several leaves count once by identity.
Other medication resource types are counted separately from prescriptions.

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

Health Summary 1.0.0 declares health tree version 1.0. Its four required
measurement grants are:

- `v1/health/measurements/heart-rate`
- `v1/health/measurements/general-body-weight/body-weight`
- `v1/health/measurements/general-blood-pressure/systolic-blood-pressure`
- `v1/health/measurements/general-blood-pressure/diastolic-blood-pressure`

The `clinical-records/conditions` group is required.
`clinical-records/medications` and `signals` are optional.
Condition groups follow SNOMED CT concepts, and medication groups follow ATC.
A group grant includes all its descendants; a directory listing `codes` is
a leaf. Node ids are readable names kept stable within a breaking version,
even if display names change. Apps copy paths from the tree rather than
build them from names or codes. A leaf may carry several equivalent codes.

Prescription leaves use the plain medication name. Administration names
end in " (given)", and Medication resource names end in " (medication record)".
Both fixture ECGs appear under `signals/ecg-recording`; the 3-channel
recording also appears under `signals/ecg-lead-i` and counts once.

The default root supplies all seven grants. Both smaller roots lack the
required health paths, so the local runner stops before processing there.
The [fixture guide](../../fixtures/README.md#health-records) describes the
invented records, and [health data paths](../../docs/03-data-paths.md#health-records)
documents their formats and absence rules.
