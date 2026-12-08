# Checklist

- [x] Confirm audit evidence and inspect the status-bar source at baseline `64d7177b`.
- [x] Add a focused regression test for compact MetadataText allocation.
- [x] Update MetadataText sizing and use it for the schema status-bar segment.
- [x] Run the focused component test, app check, formatting, UI architecture gate and locked native release build.
- [x] Capture and inspect status-bar runtime output at the host's available dimensions in light/dark themes.
- [ ] Capture and inspect exact 1440×900 and 1920×1080 logical viewports. Host-capped frames are preserved, but they do not satisfy this gate.
- [x] Review diff and complete evidence handoff.
