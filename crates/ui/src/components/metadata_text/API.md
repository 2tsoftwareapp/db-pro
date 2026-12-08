# MetadataText API

Import from `db_pro_ui::components::metadata_text` or the crate root.

```rust
MetadataText::new("analytics_customer_events_archive", theme)
    .max_width(220.0)
    .show(ui);
```

- `MetadataText::new(text, theme)` creates a one-line metadata label.
- `.max_width(points)` sets an optional upper bound in logical points. The final width never exceeds the immediate parent's available width. Without this setting, the label uses the available width.
- `.show(ui) -> Response` measures text with the shared body font, truncates at Unicode character boundaries with an ellipsis, allocates only the displayed text width, and shows the full original string in a tooltip only when truncation occurs.
- The accessibility label always retains the full original value.

The component does not own persistence, copy actions, or identifier formatting.
