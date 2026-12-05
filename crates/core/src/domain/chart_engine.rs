use std::collections::BTreeMap;

/// Chart visualization kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChartKind {
    #[default]
    Bar,
    Line,
    Area,
    Scatter,
    Pie,
}

impl std::fmt::Display for ChartKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bar => write!(f, "Bar"),
            Self::Line => write!(f, "Line"),
            Self::Area => write!(f, "Area"),
            Self::Scatter => write!(f, "Scatter"),
            Self::Pie => write!(f, "Pie"),
        }
    }
}

/// Aggregation options for reducing points before charting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChartAggregation {
    #[default]
    None,
    Count,
    Sum,
    Average,
    Min,
    Max,
}

impl std::fmt::Display for ChartAggregation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::None => write!(f, "None"),
            Self::Count => write!(f, "Count"),
            Self::Sum => write!(f, "Sum"),
            Self::Average => write!(f, "Average"),
            Self::Min => write!(f, "Min"),
            Self::Max => write!(f, "Max"),
        }
    }
}

/// Protocol-neutral column descriptor for chart projection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChartColumn<'a> {
    pub name: &'a str,
    pub data_type: &'a str,
}

/// Protocol-neutral cell value for chart projection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ChartCell<'a> {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    DecimalStr(&'a str),
    Text(&'a str),
    Json(&'a str),
    Bytes(&'a str),
}

/// Chart configuration that survives tab switches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartConfig {
    pub chart_kind: ChartKind,
    pub x_column: Option<usize>,
    pub y_column: Option<usize>,
    pub series_column: Option<usize>,
    pub aggregation: ChartAggregation,
    pub max_points: usize,
}

impl Default for ChartConfig {
    fn default() -> Self {
        Self::new()
    }
}

impl ChartConfig {
    pub const DEFAULT_MAX_POINTS: usize = 1000;

    pub fn new() -> Self {
        Self {
            chart_kind: ChartKind::Bar,
            x_column: None,
            y_column: None,
            series_column: None,
            aggregation: ChartAggregation::None,
            max_points: Self::DEFAULT_MAX_POINTS,
        }
    }
}

/// A single data point extracted from a result row.
#[derive(Debug, Clone, PartialEq)]
pub struct ChartPoint {
    pub x: f64,
    pub y: f64,
    pub label: String,
    pub series: String,
}

/// Projection outcome with explicit NULL and non-numeric skip accounting.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ChartProjection {
    pub points: Vec<ChartPoint>,
    /// Rows skipped because Y was NULL.
    pub skipped_null_y: usize,
    /// Rows skipped because Y was non-NULL but could not be parsed as a finite number.
    pub skipped_non_numeric_y: usize,
    /// Rows whose X was NULL or non-numeric and fell back to the row index (or "NULL" in Pie).
    pub x_fallback_to_index: usize,
}

impl ChartProjection {
    pub fn total_skipped_y(&self) -> usize {
        self.skipped_null_y + self.skipped_non_numeric_y
    }
}

/// Protocol-neutral chart projection engine.
pub struct ChartEngine;

impl ChartEngine {
    pub const MAX_POINTS: usize = 1000;
    const MAX_PIE_SLICES: usize = 12;

    /// Extract a finite numeric value from a cell. Returns `None` for NULL, non-numeric, or NaN/inf.
    pub fn cell_to_numeric(cell: &ChartCell<'_>) -> Option<f64> {
        match cell {
            ChartCell::Null | ChartCell::Bytes(_) => None,
            ChartCell::Bool(v) => Some(if *v { 1.0 } else { 0.0 }),
            ChartCell::Int(v) => Some(*v as f64),
            ChartCell::Float(v) => v.is_finite().then_some(*v),
            ChartCell::DecimalStr(v) | ChartCell::Text(v) => parse_finite_number(v),
            ChartCell::Json(v) => v
                .trim()
                .parse::<serde_json::Number>()
                .ok()
                .and_then(|n| n.as_f64())
                .filter(|n| n.is_finite()),
        }
    }

    /// True when `data_type` represents a numeric SQL column.
    pub fn is_numeric_column(data_type: &str) -> bool {
        let lower = data_type.to_ascii_lowercase();
        matches!(
            lower.as_str(),
            "int"
                | "integer"
                | "bigint"
                | "smallint"
                | "tinyint"
                | "decimal"
                | "numeric"
                | "float"
                | "double"
                | "real"
                | "number"
        ) || lower.contains("int")
            || lower.contains("float")
            || lower.contains("double")
            || lower.contains("decimal")
            || lower.contains("numeric")
            || lower.contains("real")
    }

    /// Choose the first numeric column for Y, preferring one different from `x_idx`.
    pub fn default_y_index(columns: &[ChartColumn<'_>], x_idx: usize) -> usize {
        let is_numeric = |idx: usize| columns.get(idx).is_some_and(|c| Self::is_numeric_column(c.data_type));
        (0..columns.len())
            .find(|idx| *idx != x_idx && is_numeric(*idx))
            .or_else(|| (0..columns.len()).find(|idx| is_numeric(*idx)))
            .unwrap_or_else(|| 1usize.min(columns.len().saturating_sub(1)))
    }

    /// Project rows according to `config.chart_kind` (dispatches Pie vs Cartesian).
    pub fn project<'a, R: AsRef<[ChartCell<'a>]>>(
        columns: &[ChartColumn<'a>],
        rows: &[R],
        config: &ChartConfig,
    ) -> ChartProjection {
        if config.chart_kind == ChartKind::Pie {
            return Self::project_pie(columns, rows, config);
        }
        Self::project_cartesian(columns, rows, config)
    }

    /// Project rows into Cartesian points (`Bar`, `Line`, `Area`, `Scatter`).
    /// Applies optional aggregation and downsampling.
    pub fn project_cartesian<'a, R: AsRef<[ChartCell<'a>]>>(
        columns: &[ChartColumn<'a>],
        rows: &[R],
        config: &ChartConfig,
    ) -> ChartProjection {
        let x_idx = config.x_column.unwrap_or(0);
        let y_idx = config.y_column.unwrap_or_else(|| Self::default_y_index(columns, x_idx));
        if x_idx >= columns.len() || y_idx >= columns.len() {
            return ChartProjection::default();
        }
        let series_idx = config.series_column.filter(|idx| *idx < columns.len());
        let cap = config.max_points.min(Self::MAX_POINTS);

        let mut projection = ChartProjection {
            points: Vec::with_capacity(rows.len().min(cap.max(1))),
            ..ChartProjection::default()
        };

        for (row_idx, row) in rows.iter().enumerate() {
            let cells = row.as_ref();
            let x_cell = cells.get(x_idx).unwrap_or(&ChartCell::Null);
            let y_cell = cells.get(y_idx).unwrap_or(&ChartCell::Null);
            let Some(y) = Self::cell_to_numeric(y_cell) else {
                record_skipped_y(y_cell, &mut projection);
                continue;
            };
            let x = Self::cell_to_numeric(x_cell).unwrap_or_else(|| {
                if matches!(x_cell, ChartCell::Null) {
                    projection.x_fallback_to_index += 1;
                }
                row_idx as f64
            });
            let series = series_idx
                .and_then(|idx| cells.get(idx))
                .map(cell_to_label)
                .unwrap_or_default();
            projection.points.push(ChartPoint {
                x,
                y,
                label: cell_to_label(x_cell),
                series,
            });
        }

        if config.aggregation != ChartAggregation::None && !projection.points.is_empty() {
            projection.points = aggregate_points(projection.points, config.aggregation);
        }
        if projection.points.len() > cap {
            projection.points = lttb_downsample(projection.points, cap);
        }
        projection
    }

    /// Project rows for a pie chart: one slice per X category (max 12 slices + "Other").
    pub fn project_pie<'a, R: AsRef<[ChartCell<'a>]>>(
        columns: &[ChartColumn<'a>],
        rows: &[R],
        config: &ChartConfig,
    ) -> ChartProjection {
        let x_idx = config.x_column.unwrap_or(0);
        let y_idx = config.y_column.unwrap_or_else(|| Self::default_y_index(columns, x_idx));
        if x_idx >= columns.len() || y_idx >= columns.len() {
            return ChartProjection::default();
        }

        let mut projection = ChartProjection::default();
        let mut groups: BTreeMap<String, (f64, usize, f64, f64)> = BTreeMap::new();

        for row in rows {
            let cells = row.as_ref();
            let x_cell = cells.get(x_idx).unwrap_or(&ChartCell::Null);
            let y_cell = cells.get(y_idx).unwrap_or(&ChartCell::Null);
            let Some(val) = Self::cell_to_numeric(y_cell) else {
                record_skipped_y(y_cell, &mut projection);
                continue;
            };
            let label = match x_cell {
                ChartCell::Null => {
                    projection.x_fallback_to_index += 1;
                    "NULL".to_owned()
                }
                other => cell_to_label(other),
            };
            accumulate_group(&mut groups, label, val);
        }

        let agg = if config.aggregation == ChartAggregation::None {
            ChartAggregation::Sum
        } else {
            config.aggregation
        };
        projection.points = build_pie_points(groups, agg, Self::MAX_PIE_SLICES);
        projection
    }
}

fn parse_finite_number(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    if let Ok(i) = trimmed.parse::<i64>() {
        return Some(i as f64);
    }
    trimmed.parse::<f64>().ok().filter(|f| f.is_finite())
}

fn record_skipped_y(cell: &ChartCell<'_>, projection: &mut ChartProjection) {
    if matches!(cell, ChartCell::Null) {
        projection.skipped_null_y += 1;
    } else {
        projection.skipped_non_numeric_y += 1;
    }
}

fn accumulate_group<K: Ord>(groups: &mut BTreeMap<K, (f64, usize, f64, f64)>, key: K, value: f64) {
    let entry = groups.entry(key).or_insert((0.0, 0, f64::INFINITY, f64::NEG_INFINITY));
    entry.0 += value;
    entry.1 += 1;
    entry.2 = entry.2.min(value);
    entry.3 = entry.3.max(value);
}

fn resolve_aggregation(agg: ChartAggregation, stats: (f64, usize, f64, f64)) -> f64 {
    let (sum, count, min, max) = stats;
    match agg {
        ChartAggregation::None | ChartAggregation::Sum => sum,
        ChartAggregation::Count => count as f64,
        ChartAggregation::Average => {
            if count > 0 {
                sum / count as f64
            } else {
                0.0
            }
        }
        ChartAggregation::Min => min,
        ChartAggregation::Max => max,
    }
}

fn build_pie_points(
    groups: BTreeMap<String, (f64, usize, f64, f64)>,
    agg: ChartAggregation,
    max_slices: usize,
) -> Vec<ChartPoint> {
    let mut entries: Vec<(String, f64)> = groups
        .into_iter()
        .map(|(label, stats)| (label, resolve_aggregation(agg, stats)))
        .collect();
    entries.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    let mut points: Vec<ChartPoint> = entries
        .iter()
        .take(max_slices)
        .map(|(label, val)| ChartPoint {
            x: *val,
            y: *val,
            label: label.clone(),
            series: String::new(),
        })
        .collect();

    if entries.len() > max_slices {
        let other_sum: f64 = entries[max_slices..].iter().map(|(_, v)| v).sum();
        points.push(ChartPoint {
            x: other_sum,
            y: other_sum,
            label: "Other".into(),
            series: String::new(),
        });
    }
    points
}

fn cell_to_label(cell: &ChartCell<'_>) -> String {
    match cell {
        ChartCell::Null => "NULL".into(),
        ChartCell::Bool(v) => v.to_string(),
        ChartCell::Int(v) => v.to_string(),
        ChartCell::Float(v) => v.to_string(),
        ChartCell::DecimalStr(v) | ChartCell::Text(v) => (*v).to_owned(),
        ChartCell::Json(v) => truncate_chars(v, 20),
        ChartCell::Bytes(v) => format!("<{} bytes>", v.len()),
    }
}

fn truncate_chars(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_owned();
    }
    let prefix: String = value.chars().take(max_chars).collect();
    format!("{prefix}…")
}

fn lttb_downsample(points: Vec<ChartPoint>, target: usize) -> Vec<ChartPoint> {
    if points.len() <= target {
        return points;
    }
    if target == 0 {
        return Vec::new();
    }
    if target == 1 {
        return vec![points[0].clone()];
    }
    if target == 2 {
        return vec![points[0].clone(), points[points.len() - 1].clone()];
    }

    let mut sampled = Vec::with_capacity(target);
    sampled.push(points[0].clone());
    let bucket_size = (points.len() - 2) as f64 / (target - 2) as f64;
    let mut a = 0usize;

    for i in 1..target - 1 {
        let next_a = (((i as f64 + 1.0) * bucket_size).floor() as usize + 1).min(points.len() - 1);
        let span = (next_a - a).max(1) as f64;
        let avg_x = points[a..next_a].iter().map(|p| p.x).sum::<f64>() / span;
        let avg_y = points[a..next_a].iter().map(|p| p.y).sum::<f64>() / span;
        let end = (((i as f64 + 2.0) * bucket_size).floor() as usize + 1).min(points.len());
        let max_idx = pick_max_triangle_idx(&points, a, end, (avg_x, avg_y));
        sampled.push(points[max_idx].clone());
        a = max_idx;
    }

    sampled.push(points[points.len() - 1].clone());
    sampled
}

fn pick_max_triangle_idx(points: &[ChartPoint], a: usize, end: usize, avg: (f64, f64)) -> usize {
    let mut max_area = f64::NEG_INFINITY;
    let mut max_idx = a;
    for (offset, p) in points[a + 1..end].iter().enumerate() {
        let area = ((points[a].x - avg.0) * (p.y - points[a].y) - (points[a].x - p.x) * (avg.1 - points[a].y)).abs();
        if area > max_area {
            max_area = area;
            max_idx = a + 1 + offset;
        }
    }
    max_idx
}

fn aggregate_points(points: Vec<ChartPoint>, agg: ChartAggregation) -> Vec<ChartPoint> {
    let mut groups: BTreeMap<(String, String), (f64, usize, f64, f64)> = BTreeMap::new();
    for p in points {
        accumulate_group(&mut groups, (p.series, p.label), p.y);
    }
    groups
        .into_iter()
        .enumerate()
        .map(|(idx, ((series, label), stats))| ChartPoint {
            x: idx as f64,
            y: resolve_aggregation(agg, stats),
            label,
            series,
        })
        .collect()
}

#[cfg(test)]
#[path = "tests/chart_engine_tests.rs"]
mod tests;
