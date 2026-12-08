# MetadataText

`MetadataText` renders a single-line database identifier within a local width and exposes its full value in a tooltip when it is truncated. It uses the shared body font and theme text color.

```rust
MetadataText::new("analytics_customer_events_archive", theme)
    .max_width(220.0)
    .show(ui);
```

Use it for secondary metadata such as schema, table, connection, or file names. Keep the complete value available to assistive technology and users who hover the shortened label.

See [API.md](API.md) for width and tooltip behavior.
