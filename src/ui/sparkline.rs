use gpui::prelude::*;
use gpui::*;

/// Tiny per-row Sparkline dimensions. The canvas is painted as stroked paths on
/// the GPU by GPUI, so a 100-row table only issues lightweight path draws.
pub const SPARKLINE_WIDTH: f32 = 46.0;
pub const SPARKLINE_HEIGHT: f32 = 16.0;

const VERTICAL_PADDING: f32 = 2.0;
const HORIZONTAL_PADDING: f32 = 1.0;

/// Map raw samples to local canvas coordinates. When `max_value` is supplied
/// (for example a Pod's memory limit or a Node's allocatable memory), values
/// are drawn relative to it so near-limit usage visibly approaches the top.
/// Otherwise the series is normalised to its own peak.
pub fn normalize_points(
    values: &[f32],
    width: f32,
    height: f32,
    max_value: Option<f32>,
) -> Vec<(f32, f32)> {
    if values.is_empty() {
        return Vec::new();
    }
    let max = max_value
        .filter(|max| *max > 0.0)
        .or_else(|| {
            values
                .iter()
                .copied()
                .filter(|value| value.is_finite())
                .fold(None, |acc: Option<f32>, value| {
                    Some(acc.map_or(value, |current| current.max(value)))
                })
        })
        .filter(|max| *max > 0.0)
        .unwrap_or(1.0);
    let usable_width = (width - HORIZONTAL_PADDING * 2.0).max(1.0);
    let usable_height = (height - VERTICAL_PADDING * 2.0).max(1.0);
    let count = values.len();
    values
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let x = if count <= 1 {
                width / 2.0
            } else {
                HORIZONTAL_PADDING + usable_width * index as f32 / (count - 1) as f32
            };
            let ratio = (value.max(0.0) / max).clamp(0.0, 1.0);
            let y = VERTICAL_PADDING + usable_height * (1.0 - ratio);
            (x, y)
        })
        .collect()
}

/// Build a GPU-painted sparkline for one row metric.
pub fn sparkline(
    values: &[f32],
    max_value: Option<f32>,
    color: Hsla,
    baseline: Hsla,
    width: f32,
    height: f32,
) -> impl IntoElement {
    let points = normalize_points(values, width, height, max_value);
    canvas(
        move |_bounds, _window, _cx| {},
        move |bounds, _, window, _cx| {
            let origin = bounds.origin;
            let mut baseline_path = PathBuilder::stroke(px(1.0));
            baseline_path.move_to(point(
                origin.x + px(1.0),
                origin.y + bounds.size.height - px(1.0),
            ));
            baseline_path.line_to(point(
                origin.x + bounds.size.width - px(1.0),
                origin.y + bounds.size.height - px(1.0),
            ));
            if let Ok(path) = baseline_path.build() {
                window.paint_path(path, baseline);
            }

            if points.is_empty() {
                return;
            }
            let mut builder =
                PathBuilder::stroke(px(1.4)).with_style(PathStyle::Stroke(StrokeOptions {
                    line_width: 1.4,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    miter_limit: 4.0,
                }));
            for (index, (x, y)) in points.iter().enumerate() {
                let target = point(origin.x + px(*x), origin.y + px(*y));
                if index == 0 {
                    builder.move_to(target);
                } else {
                    builder.line_to(target);
                }
            }
            if let Ok(path) = builder.build() {
                window.paint_path(path, color);
            }

            // A small end marker makes single-sample rows and flat series legible.
            if let Some((x, y)) = points.last() {
                let cx = origin.x + px(*x);
                let cy = origin.y + px(*y);
                let r = px(1.4);
                let mut marker_builder = PathBuilder::fill();
                marker_builder.move_to(point(cx - r, cy));
                marker_builder.line_to(point(cx, cy - r));
                marker_builder.line_to(point(cx + r, cy));
                marker_builder.line_to(point(cx, cy + r));
                marker_builder.close();
                if let Ok(path) = marker_builder.build() {
                    window.paint_path(path, color);
                }
            }
        },
    )
    .w(px(width))
    .h(px(height))
}

#[cfg(test)]
mod tests {
    use super::normalize_points;

    #[test]
    fn empty_series_has_no_points() {
        assert!(normalize_points(&[], 40.0, 16.0, None).is_empty());
    }

    #[test]
    fn points_span_width_and_respect_scale_max() {
        let points = normalize_points(&[0.0, 5.0, 10.0], 42.0, 16.0, Some(10.0));
        assert_eq!(points.len(), 3);
        assert!((points[0].0 - 1.0).abs() < 0.01);
        assert!((points[2].0 - 41.0).abs() < 0.01);
        assert!((points[0].1 - 14.0).abs() < 0.01);
        assert!((points[2].1 - 2.0).abs() < 0.01);

        // Values above the ceiling are clamped to the top of the canvas.
        let clamped = normalize_points(&[12.0], 42.0, 16.0, Some(10.0));
        assert!((clamped[0].1 - 2.0).abs() < 0.01);
    }

    #[test]
    fn series_without_limits_normalises_to_its_peak() {
        let points = normalize_points(&[2.0, 4.0, 8.0], 42.0, 16.0, None);
        assert!((points[0].1 - 11.0).abs() < 0.01);
        assert!((points[2].1 - 2.0).abs() < 0.01);

        let flat = normalize_points(&[0.0, 0.0], 42.0, 16.0, None);
        assert_eq!(flat[0].1, flat[1].1);
    }
}
