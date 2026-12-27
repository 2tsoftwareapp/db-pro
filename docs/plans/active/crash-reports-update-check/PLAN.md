# Plan: crash reports and update check (#660)

State: RUNTIME_VERIFY

- A panic writes a redacted report to `<data_dir>/crashes/`, newest 10 kept; the next launch points to it.
- Update check against the latest GitHub release, on launch (opt-out) and on demand. It only links to the release page.

Out of scope: downloading or installing updates, and therefore checksum or signature verification.
