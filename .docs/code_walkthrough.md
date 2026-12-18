# Code Walkthrough

This guide provides a deep dive into the critical paths of the KubeSpark codebase.

## 1. Application Initialization (`src/app.rs`)

The `KubeSparkApp::new` method is the constructor. It does more than just create a struct:

```rust
pub fn new(cx: &mut Context<Self>) -> Self {
    // 1. Initialize Clients
    let kube_client = Arc::new(KubeClient::new());
    
    // 2. Setup Async Channels for Init Data
    let (tx, rx) = oneshot::channel();
    let client_clone = kube_client.clone();
    
    // 3. Spawn a Background Task (on Tokio Runtime)
    // The 'tokio::spawn' here runs on the global runtime created in main.rs
    tokio::spawn(async move {
        // Heavy lifting: file I/O, parsing YAML, network discovery
        let contexts = KubeClient::list_contexts().await.unwrap_or_default();
        let current = KubeClient::get_current_context().await.unwrap_or_default();
        
        // Send data back
        let _ = tx.send((contexts, current));
    });

    // 4. Spawn a UI Listener
    // This runs on the UI thread but waits for the async "rx" safely
    cx.spawn(move |this, mut cx| async move {
        if let Ok((contexts, current)) = rx.await {
            // Update UI state inside the 'update' closure
            this.update(&mut cx, |app, cx| {
                app.available_contexts = contexts;
                app.current_context = current;
                cx.notify(); // Triggers a re-render
            });
        }
    }).detach();

    // 5. Return Initial State
    Self { ... }
}
```

**Key Takeaway**: We leverage `tokio::spawn` for the actual work and `cx.spawn` to handle the *result* and update the UI.

## 2. Context Switching (`src/app.rs`)

When a user clicks a context in the Sidebar dropdown:

```rust
pub fn switch_context(&mut self, ctx_name: String, cx: &mut Context<Self>) {
    // 1. Optimistic UI Update
    self.show_context_menu = false;
    self.current_context = ctx_name.clone();
    cx.notify(); // Re-renders the sidebar immediately with new text
    
    // 2. Async Connection
    let client = self.kube_client.clone();
    
    cx.spawn(move |this, mut cx| async move {
        // Blocks on background thread, not UI
        let _ = client.connect_with_context(&ctx_name).await;
        
        // 3. Confirm Connection
        this.update(&mut cx, |app, cx| {
            app.connection_status = ConnectionStatus::Connected;
            cx.notify();
        });
    }).detach();
}
```

## 3. UI Rendering (`src/app.rs` -> `src/ui/*.rs`)

The `render` loop is declarative. The root view composes the titlebar, a resizable sidebar, and the active content area (dashboard, resource list, or inspector).

```rust
impl Render for KubeSparkApp {
    fn render(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        // Get current settings for styling
        let settings = self.settings_manager.get_settings();
        let glass_style = GlassStyle::new(
            settings.appearance.glassomorphism_enabled,
            settings.appearance.blur_intensity,
            settings.appearance.glass_opacity,
        );

        // Live sidebar width (collapsed or persisted)
        let live_sidebar_width = if self.is_sidebar_collapsed {
            px(52.0)
        } else {
            self.resizable_state.read(cx).sizes().first().copied().unwrap_or(self.sidebar_width)
        };

        // If settings are shown, render settings panel instead
        if self.show_settings { ... }

        // Otherwise render main layout with overlays
        div()
            .flex().flex_col().h_full().w_full()
            .child(self.render_title_bar(live_sidebar_width, cx, &colors))
            .child(...main content...)
            .child(overlay_shell(...))
    }
}
```

## 4. Kubernetes Client (`src/kubernetes/client.rs`)

The client wraps `kube::Client` and `kube::config::Kubeconfig`.

- **`list_contexts`**: Reads `~/.kube/config` directly using `Kubeconfig::read()`. This prevents needing to initialize a full client just to see what clusters are available.
- **`connect_with_context`**: Re-initializes the internal `kube::Client` to point to the selected cluster. All subsequent calls use this new active client.
- **`list_resources`**: Dispatches to typed listers for the 26 built-in kinds, or dynamic calls for the API Catalog.

## 5. Manifest Editor & YAML Completions (`src/ui/yaml_completion.rs`, `src/ui/yaml_schema.rs`)

The Create Resources and Edit YAML modals use the gpui-kit `Editor` component backed by `EditorState`, configured with:

- **Syntax highlighting** via the `syntect` feature (YAML grammar).
- **Line numbers**, code folding, auto-close pairs, and YAML-aware smart indentation (Enter increases indent after keys ending in `:`, block scalars, and sequence items).
- **Schema-driven completions** provided by `KubernetesYamlProvider` implementing `CompletionProvider`:
  - `completions_at(text, offset)` parses the YAML document up to the cursor, infers the ancestor path from indentation, and distinguishes key vs. value context.
  - Suggestions cover: root and nested Kubernetes keys, `kind` filtered by `apiVersion`, recommended `apiVersion` per kind, enum values (Service types, Secret types, restart policies, probe schemes, boolean fields), scalar list items (`accessModes`, RBAC verbs/resources, Linux capabilities), and workload/pod/service/ingress/network-policy/RBAC/HPA/PDB/PVC/PV/StorageClass/namespace paths.
  - `is_completion_trigger` returns true only for single non-whitespace characters (not pastes or newlines); `Ctrl+Space` requests completions on demand.
  - Completion items use `CompletionTextEdit::Edit(TextEdit { range, new_text })` with `RopeExt::offset_to_position` for precise byte-range replacement.
- **Language config** registered at startup via `set_language_config("yaml", ...)` to enable smart indent.

The engine is pure and offline — 18 unit tests validate parsing, filtering, prefix replacement, quoted values, list items, enums, booleans, and suppression inside comments/block scalars.

## 6. Overlay System (`src/app.rs`)

All modals (Create Resources, API Catalog, Scale, Exec, Port Forward, Delete confirmation, Command Palette, Settings) are rendered through a unified `modal_shell` that provides:
- Backdrop click-to-dismiss
- Consistent header with title, subtitle, and status/error banner
- Footer with primary/secondary actions
- Esc to close, focus management, and per-overlay key handling (e.g., palette ↑/↓/↵/Esc, catalog Esc for back/close).
