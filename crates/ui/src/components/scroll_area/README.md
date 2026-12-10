# ScrollArea

Native egui scroll container preserving the builder API of `ScrollArea`.
Configuration lives in `config.rs`, axis and visual lifecycle decisions live in `handler.rs`,
and rendering in `ui.rs`.

```rust
ScrollArea::new(theme).both().max_height(400.0).show(ui, |ui| {
    ui.label("Scrollable content");
});
```

`horizontal`, `vertical`, and `both` preserve egui's `[horizontal, vertical]` axis order.
Use `.scrollbars(true)` for a draggable thumb when content overflows. The shared theme
reserves a gutter for its hover width, keeping text and trailing badges clear of the thumb.
egui owns wheel, dragging, scroll state and accessible controls.
