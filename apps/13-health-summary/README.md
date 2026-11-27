# 13 - health-summary

Counts recorded heart rate, body weight and blood pressure entries, with
numeric ranges per exact unit and counts of each recorded time field.
It counts observations by category and condition records by code and each
recorded status. Optional data adds prescription records and ECG lengths.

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

The default root supplies all eight grants. Both smaller roots lack the
required health paths, so the local runner stops before processing there.
The [fixture guide](../../fixtures/README.md#health-records) describes the
invented records, and [health data paths](../../docs/03-data-paths.md#health-records)
documents their formats and absence rules.
