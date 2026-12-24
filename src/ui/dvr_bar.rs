use crate::core::dvr::{DvrEvent, DvrStatus};
use crate::theme::ThemeColors;
use crate::ui::components::TooltipExt;
use crate::ui::icons;
use gpui::prelude::*;
use gpui::*;
use std::cell::RefCell;
use std::rc::Rc;

pub struct DvrBarView<'a> {
    pub colors: &'a ThemeColors,
    pub status: DvrStatus,
    pub time_travel_ms: Option<i64>,
    pub oldest_ms: i64,
    pub newest_ms: i64,
    pub incidents: &'a [DvrEvent],
    pub gaps: &'a [(i64, i64)],
    pub collapsed: bool,
    pub export_message: Option<&'a (String, bool)>,
}

pub type DvrAction = Rc<dyn Fn(&mut Window, &mut App)>;
pub type DvrScrubAction = Rc<dyn Fn(i64, &mut Window, &mut App)>;

pub struct DvrBarActions {
    pub on_scrub: DvrScrubAction,
    pub on_toggle_pause: DvrAction,
    pub on_clear: DvrAction,
    pub on_prev: DvrAction,
    pub on_next: DvrAction,
    pub on_live: DvrAction,
    pub on_export: DvrAction,
    pub on_toggle_collapsed: DvrAction,
}

fn format_hms(ts_ms: i64) -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ts_ms)
        .map(|time| {
            time.with_timezone(&chrono::Local)
                .format("%H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|| "--:--:--".to_string())
}

fn format_offset(delta_ms: i64) -> String {
    let total_secs = delta_ms.abs() / 1000;
    let minutes = total_secs / 60;
    let secs = total_secs % 60;
    if minutes >= 60 {
        format!("{}h {:02}m", minutes / 60, minutes % 60)
    } else {
        format!("{minutes}m {secs:02}s")
    }
}

fn bar_button(
    id: &'static str,
    icon_path: &'static str,
    label: &'static str,
    tooltip: &'static str,
    colors: &ThemeColors,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let hover_bg = colors.bg_element_hover;
    div()
        .id(id)
        .h(px(22.0))
        .px_2()
        .flex()
        .items_center()
        .justify_center()
        .gap_1p5()
        .rounded_md()
        .flex_shrink_0()
        .cursor(CursorStyle::PointingHand)
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(colors.text_secondary)
        .hover(move |style| style.bg(hover_bg))
        .tooltip_content(tooltip, tooltip, colors)
        .on_click(on_click)
        .child(icons::icon(icon_path, 12.0, colors.text_secondary))
        .when(!label.is_empty(), |el| el.child(label))
}

pub fn render_dvr_bar(view: DvrBarView<'_>, actions: DvrBarActions) -> AnyElement {
    let colors = view.colors;
    let replay = view.time_travel_ms;
    let paused = view.status.paused;
    let disk_error = view.status.disk_error;

    let state_pill = if let Some(target) = replay {
        let label = format!(
            "REPLAY: {} (-{})",
            format_hms(target),
            format_offset(view.newest_ms - target)
        );
        div()
            .h(px(22.0))
            .px_2()
            .flex()
            .items_center()
            .gap_1p5()
            .rounded_md()
            .bg(Hsla::from(colors.status_warning).alpha(0.18))
            .border_1()
            .border_color(Hsla::from(colors.status_warning).alpha(0.5))
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.status_warning)
            .child(icons::icon(icons::HISTORY, 11.0, colors.status_warning))
            .child(label)
    } else {
        div()
            .h(px(22.0))
            .px_2()
            .flex()
            .items_center()
            .gap_1p5()
            .rounded_md()
            .bg(Hsla::from(colors.status_ok).alpha(0.16))
            .border_1()
            .border_color(Hsla::from(colors.status_ok).alpha(0.45))
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.status_ok)
            .child(
                div()
                    .w(px(6.0))
                    .h(px(6.0))
                    .rounded_full()
                    .bg(colors.status_ok),
            )
            .child("LIVE")
    };

    let disk_pill = if disk_error {
        Some(
            div()
                .id("dvr-disk-error-pill")
                .h(px(22.0))
                .px_2()
                .flex()
                .items_center()
                .rounded_md()
                .bg(Hsla::from(colors.status_warning).alpha(0.18))
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.status_warning)
                .tooltip_content(
                    "DVR Paused (Disk Error)",
                    view.status
                        .last_error
                        .clone()
                        .unwrap_or_else(|| "Check available disk space.".to_string()),
                    colors,
                )
                .child("DVR Paused (Disk Error)"),
        )
    } else {
        None
    };

    if view.collapsed {
        let on_expand = actions.on_toggle_collapsed.clone();
        return div()
            .id("dvr-bar")
            .h(px(22.0))
            .w_full()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .bg(colors.bg_panel)
            .border_t_1()
            .border_color(colors.border_subtle)
            .text_xs()
            .child(state_pill)
            .children(disk_pill)
            .child(div().flex_1())
            .child(bar_button(
                "dvr-expand",
                icons::CHEVRON_UP,
                "History",
                "Expand DVR Timeline",
                colors,
                move |_, window, cx| on_expand(window, cx),
            ))
            .into_any_element();
    }

    let oldest = view.oldest_ms;
    let newest = view.newest_ms.max(oldest + 1);
    let span = (newest - oldest).max(1) as f32;
    let incidents: Vec<(i64, i64, String, String, String)> = view
        .incidents
        .iter()
        .rev()
        .take(400)
        .rev()
        .map(|event| {
            (
                event.ts_ms,
                event.severity,
                format!("{} · {} · {}", event.reason, event.kind, event.name),
                format!(
                    "{} UTC — {}/{} · {}",
                    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(event.ts_ms)
                        .map(|time| time.format("%H:%M:%S").to_string())
                        .unwrap_or_default(),
                    event.namespace,
                    event.name,
                    event.message
                ),
                event.reason.clone(),
            )
        })
        .collect();
    let gaps: Vec<(i64, i64)> = view.gaps.to_vec();
    let bounds_slot: Rc<RefCell<Option<Bounds<Pixels>>>> = Rc::new(RefCell::new(None));
    let bounds_for_canvas = bounds_slot.clone();

    let canvas_oldest = oldest;
    let canvas_newest = newest;
    let canvas_incidents = incidents.clone();
    let canvas_gaps = gaps.clone();
    let canvas_colors = colors.clone();
    let canvas_replay = replay;

    let track =
        div()
            .id("dvr-track")
            .relative()
            .flex_1()
            .min_w(px(160.0))
            .h(px(24.0))
            .rounded_md()
            .cursor(CursorStyle::PointingHand)
            .on_mouse_down(MouseButton::Left, {
                let bounds_slot = bounds_slot.clone();
                let on_scrub = actions.on_scrub.clone();
                move |event: &MouseDownEvent, window, cx| {
                    let Some(bounds) = *bounds_slot.borrow() else {
                        return;
                    };
                    let width = f32::from(bounds.size.width).max(1.0);
                    let x = f32::from(event.position.x - bounds.origin.x);
                    let frac = (x / width).clamp(0.0, 1.0);
                    let ts = oldest + (frac * span) as i64;
                    on_scrub(ts, window, cx);
                }
            })
            .on_mouse_move({
                let bounds_slot = bounds_slot.clone();
                let on_scrub = actions.on_scrub.clone();
                move |event: &MouseMoveEvent, window, cx| {
                    if event.pressed_button != Some(MouseButton::Left) {
                        return;
                    }
                    let Some(bounds) = *bounds_slot.borrow() else {
                        return;
                    };
                    let width = f32::from(bounds.size.width).max(1.0);
                    let x = f32::from(event.position.x - bounds.origin.x);
                    let frac = (x / width).clamp(0.0, 1.0);
                    let ts = oldest + (frac * span) as i64;
                    on_scrub(ts, window, cx);
                }
            })
            .child(
                canvas(
                    move |bounds, _window, _cx| {
                        *bounds_for_canvas.borrow_mut() = Some(bounds);
                    },
                    move |bounds, _state, window, _cx| {
                        let origin = bounds.origin;
                        let width = f32::from(bounds.size.width);
                        let height = f32::from(bounds.size.height);
                        // Base track.
                        window.paint_quad(fill(
                            bounds,
                            Hsla::from(canvas_colors.bg_element).alpha(0.8),
                        ));
                        let x_for = |ts: i64| {
                            let frac = ((ts - canvas_oldest) as f32
                                / (canvas_newest - canvas_oldest).max(1) as f32)
                                .clamp(0.0, 1.0);
                            origin.x + px(frac * width)
                        };
                        // Hatched gray recording gaps.
                        let gap_color = Hsla::from(canvas_colors.text_muted).alpha(0.35);
                        for (start, end) in &canvas_gaps {
                            let start = (*start).clamp(canvas_oldest, canvas_newest);
                            let end = (*end).clamp(canvas_oldest, canvas_newest);
                            if end <= start {
                                continue;
                            }
                            let x0 = x_for(start);
                            let x1 = x_for(end);
                            let gap_bounds = Bounds::new(
                                point(x0, origin.y),
                                size((x1 - x0).max(px(2.0)), px(height)),
                            );
                            window.paint_quad(fill(
                                gap_bounds,
                                Hsla::from(canvas_colors.text_muted).alpha(0.18),
                            ));
                            let mut hatch = PathBuilder::stroke(px(1.0));
                            let step = 6.0f32;
                            let mut x = f32::from(x0) - height;
                            while x < f32::from(x1) {
                                let start_x = x.max(f32::from(x0));
                                let start_y =
                                    origin.y + px((start_x - f32::from(x0)).min(height).max(0.0));
                                let end_x = (x + height).min(f32::from(x1));
                                let end_y = origin.y + px((end_x - x).max(0.0).min(height));
                                if end_x > start_x {
                                    hatch.move_to(point(px(start_x), start_y));
                                    hatch.line_to(point(px(end_x), end_y));
                                }
                                x += step;
                            }
                            if let Ok(path) = hatch.build() {
                                window.paint_path(path, gap_color);
                            }
                        }
                        // Incident ticks: amber warnings, tall red criticals.
                        for (ts, severity, _, _, _) in &canvas_incidents {
                            if *ts < canvas_oldest || *ts > canvas_newest {
                                continue;
                            }
                            let x = x_for(*ts);
                            let critical = *severity >= 2;
                            let color = if critical {
                                Hsla::from(canvas_colors.status_error)
                            } else {
                                Hsla::from(canvas_colors.status_warning)
                            };
                            let tick_height = if critical { height } else { height * 0.55 };
                            let y = if critical {
                                origin.y
                            } else {
                                origin.y + px(height - tick_height)
                            };
                            let tick_bounds = Bounds::new(
                                point(x - px(1.0), y),
                                size(px(if critical { 3.0 } else { 2.0 }), px(tick_height)),
                            );
                            window.paint_quad(fill(tick_bounds, color));
                        }
                        // Playhead.
                        let playhead_ts = canvas_replay.unwrap_or(canvas_newest);
                        let x = x_for(playhead_ts);
                        let playhead_color = if canvas_replay.is_some() {
                            Hsla::from(canvas_colors.status_warning)
                        } else {
                            Hsla::from(canvas_colors.status_ok)
                        };
                        window.paint_quad(fill(
                            Bounds::new(point(x - px(1.0), origin.y), size(px(2.0), px(height))),
                            playhead_color,
                        ));
                        window.paint_quad(fill(
                            Bounds::new(
                                point(x - px(3.0), origin.y - px(2.0)),
                                size(px(6.0), px(6.0)),
                            ),
                            playhead_color,
                        ));
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .children(incidents.iter().enumerate().map(
                |(index, (ts, severity, title, detail, _))| {
                    let frac = ((*ts - oldest) as f32 / span).clamp(0.0, 1.0);
                    let critical = *severity >= 2;
                    let color = if critical {
                        colors.status_error
                    } else {
                        colors.status_warning
                    };
                    let on_scrub = actions.on_scrub.clone();
                    let snap_to = (ts - 5_000).clamp(oldest, newest);
                    div()
                        .id(SharedString::from(format!("dvr-tick-{index}")))
                        .absolute()
                        .left(relative(frac))
                        .top(px(1.0))
                        .ml(px(-4.0))
                        .w(px(8.0))
                        .h(px(20.0))
                        .cursor(CursorStyle::PointingHand)
                        .tooltip_content(title.clone(), detail.clone(), colors)
                        .on_click(move |_, window, cx| {
                            on_scrub(snap_to, window, cx);
                        })
                        .child(
                            div()
                                .w(px(if critical { 3.0 } else { 2.0 }))
                                .h(px(if critical { 20.0 } else { 12.0 }))
                                .rounded_sm()
                                .bg(color),
                        )
                },
            ));

    let on_prev = actions.on_prev.clone();
    let on_next = actions.on_next.clone();
    let on_live = actions.on_live.clone();
    let on_export = actions.on_export.clone();
    let on_pause = actions.on_toggle_pause.clone();
    let on_clear = actions.on_clear.clone();
    let on_collapse = actions.on_toggle_collapsed.clone();
    let live_disabled = replay.is_none();

    div()
        .id("dvr-bar")
        .h(px(36.0))
        .w_full()
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .bg(colors.bg_panel)
        .border_t_1()
        .border_color(colors.border_subtle)
        .text_xs()
        .child(state_pill)
        .children(disk_pill)
        .child(bar_button(
            "dvr-pause",
            if paused { icons::PLAY } else { icons::PAUSE },
            if paused { "Resume" } else { "Pause" },
            "Pause or resume local DVR recording for this context",
            colors,
            move |_, window, cx| on_pause(window, cx),
        ))
        .child(bar_button(
            "dvr-clear",
            icons::TRASH,
            "Clear",
            "Clear DVR history for this cluster context",
            colors,
            move |_, window, cx| on_clear(window, cx),
        ))
        .child(track)
        .child(bar_button(
            "dvr-prev",
            icons::CHEVRON_LEFT,
            "Prev",
            "Previous incident marker",
            colors,
            move |_, window, cx| on_prev(window, cx),
        ))
        .child(bar_button(
            "dvr-next",
            icons::CHEVRON_RIGHT,
            "Next",
            "Next incident marker",
            colors,
            move |_, window, cx| on_next(window, cx),
        ))
        .child({
            let hover = colors.bg_element_hover;
            let live_fg = if live_disabled {
                colors.text_muted
            } else {
                colors.status_warning
            };
            div()
                .id("dvr-return-live")
                .h(px(22.0))
                .px_2()
                .flex()
                .items_center()
                .gap_1p5()
                .rounded_md()
                .flex_shrink_0()
                .cursor(CursorStyle::PointingHand)
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(live_fg)
                .when(!live_disabled, |el| el.hover(move |style| style.bg(hover)))
                .tooltip_content(
                    "Return to Live",
                    "Resume live cluster state (Esc or ⌘L)",
                    colors,
                )
                .on_click(move |_, window, cx| {
                    if !live_disabled {
                        on_live(window, cx);
                    }
                })
                .child(icons::icon(icons::ACTIVITY, 12.0, live_fg))
                .child("Return to Live")
        })
        .child(bar_button(
            "dvr-export",
            icons::DOWNLOAD,
            "Export Snapshot",
            "Export the redacted state at the playhead as Markdown",
            colors,
            move |_, window, cx| on_export(window, cx),
        ))
        .when(view.export_message.is_some(), |el| {
            let (message, is_error) = view.export_message.unwrap();
            el.child(
                div()
                    .id("dvr-export-message")
                    .max_w(px(240.0))
                    .truncate()
                    .text_xs()
                    .text_color(if *is_error {
                        colors.status_error
                    } else {
                        colors.text_muted
                    })
                    .tooltip_content(message.clone(), message.clone(), colors)
                    .child(message.clone()),
            )
        })
        .child(bar_button(
            "dvr-collapse",
            icons::CHEVRON_DOWN,
            "",
            "Collapse DVR Timeline",
            colors,
            move |_, window, cx| on_collapse(window, cx),
        ))
        .into_any_element()
}
