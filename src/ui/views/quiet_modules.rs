//! Quiet Instrument v0.2 exact-layout native GPUI views for Pages 16–22 and 27:
//! - CI/CD & Releases (Pages 16, 21, 22)
//! - Observability Hub & Traces (Page 17)
//! - Agent Observability / AgentOps (Page 18)
//! - Data Pipelines & MLOps (Page 19)
//! - LLMOps Console (Page 20)
//! - Local Plugins & Extensions (Page 27)
//!
//! Layout tokens match `kubespark-tokens.css` & `Kubespark.fig`:
//! - Canvas `#131518` / `#F5F6F7`, Surface `#1B1E23` / `#FFFFFF`, Hairline `1px`
//! - 28px controls (6px radius), 8px cards, 30px table header, 34px table rows
//! - Zero dotted chips: standalone vector icons + clean text labels on soft tonal washes
//! - Honest empty table states (no fabricated cluster telemetry)

use crate::modules::obs_hub::OtlpSinkConfig;
use crate::modules::plugins::NATIVE_EXTENSION_SLOTS;
use crate::theme::ThemeColors;
use crate::ui::icons;
use gpui::prelude::*;
use gpui::*;

fn screen_header(
    title: &'static str,
    subtitle: &'static str,
    actions: Vec<AnyElement>,
    colors: &ThemeColors,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .child(
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .child(
                    div()
                        .text_xl()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.text_primary)
                        .child(title),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.text_muted)
                        .child(subtitle),
                ),
        )
        .child(div().flex().items_center().gap_2().children(actions))
}

fn action_btn(
    icon_path: &'static str,
    label: &'static str,
    primary: bool,
    colors: &ThemeColors,
) -> AnyElement {
    let (bg, fg, border): (Rgba, Rgba, Rgba) = if primary {
        (colors.accent, colors.text_inverse, colors.accent)
    } else {
        (colors.bg_panel, colors.text_primary, colors.border_subtle)
    };
    div()
        .h(px(28.0))
        .px_2p5()
        .flex()
        .items_center()
        .justify_center()
        .gap_1p5()
        .rounded(px(6.0))
        .bg(bg)
        .border_1()
        .border_color(border)
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(fg)
        .opacity(0.65)
        .child(icons::icon(icon_path, 13.0, fg))
        .child(div().line_height(relative(1.0)).child(label))
        .into_any_element()
}

fn status_chip(
    icon_path: &'static str,
    label: &'static str,
    fg: Rgba,
    bg: Hsla,
) -> impl IntoElement {
    div()
        .h(px(22.0))
        .px_2()
        .flex()
        .items_center()
        .justify_center()
        .gap_1()
        .rounded(px(6.0))
        .bg(bg)
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(fg)
        .child(icons::icon(icon_path, 11.0, fg))
        .child(div().line_height(relative(1.0)).child(label))
}

fn segmented_tabs(tabs: &[(&'static str, bool)], colors: &ThemeColors) -> impl IntoElement {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .self_start()
        .gap_1()
        .p_1()
        .rounded(px(6.0))
        .bg(colors.bg_panel)
        .border_1()
        .border_color(colors.border_subtle)
        .children(tabs.iter().map(|(label, active)| {
            div()
                .h(px(24.0))
                .px_2p5()
                .flex()
                .items_center()
                .rounded(px(4.0))
                .bg(if *active {
                    colors.bg_element
                } else {
                    colors.bg_panel
                })
                .text_xs()
                .font_weight(if *active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(if *active {
                    colors.text_primary
                } else {
                    colors.text_muted
                })
                .child(*label)
        }))
}

fn kpi_card(
    label: &'static str,
    value: &'static str,
    sub: &'static str,
    sub_color: Rgba,
    colors: &ThemeColors,
) -> impl IntoElement {
    div()
        .flex_1()
        .min_w(px(140.0))
        .flex()
        .flex_col()
        .gap_1()
        .p_3()
        .rounded(px(8.0))
        .bg(colors.bg_panel)
        .border_1()
        .border_color(colors.border_subtle)
        .child(
            div()
                .text_xs()
                .text_color(colors.text_muted)
                .child(label),
        )
        .child(
            div()
                .text_2xl()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_primary)
                .child(value),
        )
        .child(div().text_xs().text_color(sub_color).child(sub))
}

fn table_shell(
    columns: &[(&'static str, f32)],
    empty_icon: &'static str,
    empty_title: &'static str,
    empty_hint: &'static str,
    colors: &ThemeColors,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .w_full()
        .rounded(px(8.0))
        .bg(colors.bg_panel)
        .border_1()
        .border_color(colors.border_subtle)
        .overflow_hidden()
        .child(
            div()
                .h(px(30.0))
                .px_3()
                .flex()
                .items_center()
                .gap_3()
                .border_b_1()
                .border_color(colors.border_subtle)
                .bg(colors.bg_app)
                .children(columns.iter().map(|(label, flex_grow)| {
                    div()
                        .flex()
                        .flex_grow(*flex_grow)
                        .min_w(px(flex_grow * 48.0))
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text_muted)
                        .child(*label)
                })),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .gap_2p5()
                .py_8()
                .px_4()
                .child(icons::icon(empty_icon, 16.0, colors.text_muted))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors.text_secondary)
                                .child(empty_title),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(colors.text_muted)
                                .child(empty_hint),
                        ),
                ),
        )
}

fn inspector_rail(
    title: &'static str,
    subtitle: &'static str,
    sections: Vec<AnyElement>,
    colors: &ThemeColors,
) -> impl IntoElement {
    div()
        .w(px(320.0))
        .flex_none()
        .flex()
        .flex_col()
        .gap_3()
        .p_4()
        .border_l_1()
        .border_color(colors.border_subtle)
        .bg(colors.bg_panel)
        .child(
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .pb_2()
                .border_b_1()
                .border_color(colors.border_subtle)
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.text_primary)
                        .child(title),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.text_muted)
                        .child(subtitle),
                ),
        )
        .children(sections)
}

fn progress_row(
    label: &'static str,
    value: &'static str,
    pct: f32,
    bar_color: Rgba,
    colors: &ThemeColors,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .text_xs()
                .child(div().text_color(colors.text_secondary).child(label))
                .child(
                    div()
                        .font_family(crate::theme::FONT_MONO)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text_primary)
                        .child(value),
                ),
        )
        .child(
            div()
                .h(px(4.0))
                .w_full()
                .rounded(px(2.0))
                .bg(colors.bg_element)
                .child(
                    div()
                        .h_full()
                        .w(relative(pct.clamp(0.0, 1.0)))
                        .rounded(px(2.0))
                        .bg(bar_color),
                ),
        )
}

fn split_shell(main: Div, rail: Option<AnyElement>, colors: &ThemeColors) -> AnyElement {
    div()
        .flex()
        .size_full()
        .bg(colors.bg_app)
        .overflow_hidden()
        .child(
            div()
                .id("quiet-module-main")
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_y_scroll()
                .p_5()
                .child(main.flex().flex_col().gap_4().w_full()),
        )
        .children(rail)
        .into_any_element()
}

/// Pages 16, 21 & 22 — CI/CD & Releases
pub fn render_cicd_view(colors: &ThemeColors) -> AnyElement {
    let main = div()
        .child(screen_header(
            "CI/CD & Releases",
            "Direct cluster deploy · Canary promotions · Horizontal autoscaling",
            vec![
                action_btn(icons::SCALE, "Scale All", false, colors),
                action_btn(icons::PLAY, "Deploy Now", true, colors),
            ],
            colors,
        ))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_3()
                .child(kpi_card("Active Releases", "0", "0 rolling · 0 canary", colors.text_muted, colors))
                .child(kpi_card("Deploys (24h)", "0", "0 succeeded · 0 rolled back", colors.text_muted, colors))
                .child(kpi_card("Success Rate", "—", "No pipeline runs yet", colors.text_muted, colors))
                .child(kpi_card("HPA Events (1h)", "0", "0 scale-up · 0 scale-down", colors.text_muted, colors)),
        )
        .child(segmented_tabs(
            &[
                ("Releases", true),
                ("Repositories (0)", false),
                ("Registries (0)", false),
                ("Runners & Build", false),
                ("Pipeline YAML", false),
                ("Secrets & Vars", false),
            ],
            colors,
        ))
        .child(table_shell(
            &[
                ("SERVICE / COMMIT", 2.2),
                ("ENV", 0.9),
                ("REPLICAS · HPA", 1.2),
                ("STATUS", 1.0),
                ("ACTIONS", 0.8),
            ],
            icons::DEPLOYMENT,
            "No CI/CD releases configured",
            "Connect a Git repository or validate a kubespark.yaml pipeline manifest to begin.",
            colors,
        ));

    let rail = inspector_rail(
        "Pipeline Stages",
        "Select a release to inspect rollout progress",
        vec![
            div()
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .rounded(px(8.0))
                .bg(colors.bg_app)
                .border_1()
                .border_color(colors.border_subtle)
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.text_muted)
                        .child("PIPELINE STAGES"),
                )
                .children([
                    "1. Build Container Image",
                    "2. SBOM & Vulnerability Scan",
                    "3. Push to Registry",
                    "4. Server-Side Dry-Run",
                    "5. Canary Traffic Shift",
                    "6. Promote 100% Production",
                ].iter().map(|step| {
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_xs()
                        .text_color(colors.text_secondary)
                        .child(icons::icon(icons::HISTORY, 11.0, colors.text_muted))
                        .child(*step)
                }))
                .into_any_element(),
            div()
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .rounded(px(8.0))
                .bg(colors.bg_app)
                .border_1()
                .border_color(colors.border_subtle)
                .child(progress_row("Traffic Split · Stable vs Canary", "—", 0.0, colors.status_ok, colors))
                .child(progress_row("Target CPU (HPA)", "—", 0.0, colors.status_info, colors))
                .child(progress_row("Target Memory (HPA)", "—", 0.0, colors.status_warning, colors))
                .into_any_element(),
        ],
        colors,
    )
    .into_any_element();

    split_shell(main, Some(rail), colors)
}

/// Page 17 — Native Observability Hub & Traces
pub fn render_observability_hub_view(colors: &ThemeColors) -> AnyElement {
    let otlp = OtlpSinkConfig::default();
    let main = div()
        .child(screen_header(
            "Observability Hub",
            "Zero-agent API proxy + optional local OTLP receiver (127.0.0.1:4317)",
            vec![action_btn(icons::PLUS, "Connect Backend", true, colors)],
            colors,
        ))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .child(status_chip(icons::INFO, "Prometheus", colors.text_secondary, Hsla::from(colors.bg_element)))
                .child(status_chip(icons::INFO, "Loki", colors.text_secondary, Hsla::from(colors.bg_element)))
                .child(status_chip(icons::INFO, "Tempo", colors.text_secondary, Hsla::from(colors.bg_element)))
                .child(status_chip(icons::ACTIVITY, "OTLP :4317", colors.text_secondary, Hsla::from(colors.bg_element)))
                .child(status_chip(icons::FLOWS, "Beyla eBPF", colors.text_secondary, Hsla::from(colors.bg_element))),
        )
        .child(segmented_tabs(
            &[
                ("Traces", true),
                ("Metrics", false),
                ("Logs", false),
                ("Service Map", false),
            ],
            colors,
        ))
        .child(table_shell(
            &[
                ("TRACE ID", 1.1),
                ("SERVICE / OPERATION", 2.3),
                ("SPANS", 0.6),
                ("DURATION", 0.9),
                ("STATUS", 0.9),
                ("AGE", 0.6),
            ],
            icons::ACTIVITY,
            "No traces ingested yet",
            "Enable the local loopback OTLP sink or connect Tempo/Jaeger to populate the waterfall.",
            colors,
        ));

    let rail = inspector_rail(
        "OTLP Local Sink Status",
        "Loopback only — secrets & keys stripped",
        vec![
            div()
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .rounded(px(8.0))
                .bg(colors.bg_app)
                .border_1()
                .border_color(colors.border_subtle)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_xs()
                        .child(div().text_color(colors.text_muted).child("gRPC Endpoint"))
                        .child(
                            div()
                                .font_family(crate::theme::FONT_MONO)
                                .text_color(colors.text_primary)
                                .child(otlp.grpc_addr),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_xs()
                        .child(div().text_color(colors.text_muted).child("HTTP Endpoint"))
                        .child(
                            div()
                                .font_family(crate::theme::FONT_MONO)
                                .text_color(colors.text_primary)
                                .child(otlp.http_addr),
                        ),
                )
                .into_any_element(),
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text_muted)
                        .child("Correlated Jump Actions"),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_1p5()
                        .child(action_btn(icons::LOGS, "Pod Logs", false, colors))
                        .child(action_btn(icons::FLOWS, "Hubble Flows", false, colors))
                        .child(action_btn(icons::HISTORY, "DVR Replay", false, colors)),
                )
                .into_any_element(),
        ],
        colors,
    )
    .into_any_element();

    split_shell(main, Some(rail), colors)
}

/// Page 18 — Agent Observability (AgentOps)
pub fn render_agentops_view(colors: &ThemeColors) -> AnyElement {
    let main = div()
        .child(screen_header(
            "Agent Runs",
            "Tool-call waterfalls, token cost, retry loop detection and guardrail rules",
            vec![action_btn(icons::ALERT, "Guardrail Rules", false, colors)],
            colors,
        ))
        .child(
            div()
                .flex()
                .gap_3()
                .child(kpi_card("Runs (24h)", "0", "OTel GenAI / Langfuse", colors.text_muted, colors))
                .child(kpi_card("Success Rate", "—", "0 loop warnings", colors.text_muted, colors))
                .child(kpi_card("Avg Tools / Run", "—", "p95 tool calls", colors.text_muted, colors))
                .child(kpi_card("Token Burn (24h)", "$0.00", "Input + output tokens", colors.text_muted, colors)),
        )
        .child(table_shell(
            &[
                ("AGENT / RUN ID", 2.2),
                ("STEPS", 0.7),
                ("TOKENS", 0.8),
                ("COST", 0.8),
                ("LATENCY", 0.8),
                ("STATUS", 1.1),
            ],
            icons::TELEMETRY,
            "No agent runs recorded",
            "Point OTel GenAI or Langfuse exporters to KubeSpark to inspect tool-call waterfalls.",
            colors,
        ));

    let rail = inspector_rail(
        "Guardrail & Loop Rule",
        "Mandatory PII & Secret redaction active",
        vec![
            div()
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .rounded(px(8.0))
                .bg(colors.bg_app)
                .border_1()
                .border_color(colors.border_subtle)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_xs()
                        .child(div().text_color(colors.text_secondary).child("Max tool repeats"))
                        .child(
                            div()
                                .font_family(crate::theme::FONT_MONO)
                                .text_color(colors.text_primary)
                                .child("2 consecutive"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_xs()
                        .child(div().text_color(colors.text_secondary).child("Max cost / run"))
                        .child(
                            div()
                                .font_family(crate::theme::FONT_MONO)
                                .text_color(colors.text_primary)
                                .child("$0.50"),
                        ),
                )
                .child(status_chip(
                    icons::SECRET,
                    "PII masking (pending integration)",
                    colors.text_secondary,
                    Hsla::from(colors.bg_element),
                ))
                .into_any_element(),
            div()
                .flex()
                .gap_2()
                .child(action_btn(icons::CODE, "Inspect Payload", false, colors))
                .child(action_btn(icons::DOWNLOAD, "Export OTel", false, colors))
                .into_any_element(),
        ],
        colors,
    )
    .into_any_element();

    split_shell(main, Some(rail), colors)
}

/// Page 19 — Data Pipelines & MLOps Registry
pub fn render_data_mlops_view(colors: &ThemeColors) -> AnyElement {
    let main = div()
        .child(screen_header(
            "Data Pipelines & DAGs",
            "Airflow, Dagster, Spark Operator, Flink and Kafka streaming pipelines",
            vec![action_btn(icons::PLAY, "Trigger Backfill", true, colors)],
            colors,
        ))
        .child(table_shell(
            &[
                ("PIPELINE / DAG", 2.0),
                ("ENGINE", 0.9),
                ("LAST RUN", 1.0),
                ("LAG / SLA", 1.3),
                ("STATUS", 1.0),
                ("ACTIONS", 0.8),
            ],
            icons::TRAINING,
            "No pipelines discovered",
            "Airflow, Dagster, Spark and Flink CRDs are detected automatically per cluster.",
            colors,
        ))
        .child(div().pt_2().child(screen_header(
            "MLOps · Experiments & Model Registry",
            "MLflow / Kubeflow lineage, drift alerts and canary promotion",
            vec![segmented_tabs(
                &[
                    ("Model Registry", true),
                    ("Experiments", false),
                    ("Drift Alerts (0)", false),
                ],
                colors,
            )
            .into_any_element()],
            colors,
        )))
        .child(table_shell(
            &[
                ("MODEL / VERSION", 2.0),
                ("STAGE", 0.9),
                ("EVAL SCORE", 0.9),
                ("GPU-HR COST", 0.9),
                ("LINEAGE / DRIFT", 1.4),
                ("ACTIONS", 0.9),
            ],
            icons::INFERENCE,
            "No registered models",
            "Connect MLflow or Kubeflow Registry to inspect eval scores and promote models.",
            colors,
        ));

    split_shell(main, None, colors)
}

/// Page 20 — LLMOps Console
pub fn render_llmops_view(colors: &ThemeColors) -> AnyElement {
    let main = div()
        .child(screen_header(
            "LLMOps · Models, LoRA & Evals",
            "Base models, hot-swapped LoRA adapters, KV-cache pressure and token cost",
            vec![action_btn(icons::PLUS, "Deploy LoRA", true, colors)],
            colors,
        ))
        .child(
            div()
                .flex()
                .gap_3()
                .child(kpi_card("Avg TTFT", "—", "Time to first token", colors.text_muted, colors))
                .child(kpi_card("Avg TPOT", "—", "Time per output token (ms)", colors.text_muted, colors))
                .child(kpi_card("Token Cost", "—", "FinOps Cost Lens", colors.text_muted, colors))
                .child(kpi_card("Eval Score", "—", "Nightly golden suite", colors.text_muted, colors)),
        )
        .child(table_shell(
            &[
                ("MODEL / ADAPTER", 2.2),
                ("KV CACHE", 0.9),
                ("$/1M TOK", 0.8),
                ("ROUTING", 1.0),
                ("EVAL", 0.7),
                ("STATUS", 0.9),
                ("ACTIONS", 0.8),
            ],
            icons::INFERENCE,
            "No served models or LoRA adapters",
            "Deploy vLLM, SGLang, Triton, TGI or Ollama workloads to populate LLMOps metrics.",
            colors,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_3()
                .p_4()
                .rounded(px(8.0))
                .bg(colors.bg_panel)
                .border_1()
                .border_color(colors.border_subtle)
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.text_primary)
                        .child("Nightly Eval Suite Run"),
                )
                .child(progress_row("Golden QA (200 prompts)", "0 / 200", 0.0, colors.status_ok, colors))
                .child(progress_row("Tool-Call Accuracy", "—", 0.0, colors.status_info, colors))
                .child(progress_row("Hallucination Safety Gate", "—", 0.0, colors.status_ok, colors)),
        );

    split_shell(main, None, colors)
}

/// Page 27 — Local Plugins & Extensions
pub fn render_plugins_view(colors: &ThemeColors) -> AnyElement {
    let main = div()
        .child(screen_header(
            "Plugins & Integrations",
            "Extend KubeSpark locally with declarative manifests or stdio JSON-RPC binaries",
            vec![
                action_btn(icons::CODE, "Open Folder", false, colors),
                action_btn(icons::PLUS, "Install Local / URL", true, colors),
            ],
            colors,
        ))
        .child(segmented_tabs(
            &[
                ("Installed (0)", true),
                ("Integrations", false),
                ("Extension Slots", false),
                ("Permissions Audit", false),
            ],
            colors,
        ))
        .child(table_shell(
            &[
                ("PLUGIN / VERSION", 2.0),
                ("RUNTIME", 1.0),
                ("UI SLOTS", 1.8),
                ("PERMISSIONS", 1.5),
                ("STATUS", 0.9),
                ("ACTIONS", 0.8),
            ],
            icons::CATALOG,
            "No local plugins installed",
            "Place declarative YAML/TOML manifests in ~/.config/kubespark/plugins/ — Secrets & WebViews are blocked.",
            colors,
        ))
        .child(
            div()
                .flex()
                .items_center()
                .flex_wrap()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text_muted)
                        .child("NATIVE SLOTS:"),
                )
                .children(NATIVE_EXTENSION_SLOTS.iter().map(|slot| {
                    div()
                        .px_2p5()
                        .py_1()
                        .rounded(px(6.0))
                        .bg(colors.bg_panel)
                        .border_1()
                        .border_color(colors.border_subtle)
                        .text_xs()
                        .text_color(colors.text_secondary)
                        .child(*slot)
                })),
        );

    split_shell(main, None, colors)
}
