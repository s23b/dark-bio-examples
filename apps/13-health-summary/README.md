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

The app declares health tree version 1.0 and requires four measurement leaves
and the conditions group. Medications and signals are optional. A group grant
includes all its descendants; a directory listing `codes` is a leaf.
The default root supplies all seven grants. Both smaller roots lack the
required health paths, so the local runner stops before processing there.
The [fixture guide](../../fixtures/README.md#health-records) describes the
invented records, and [health data paths](../../docs/03-data-paths.md#health-records)
documents their formats and absence rules.
