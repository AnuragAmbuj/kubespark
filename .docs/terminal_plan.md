# Inline Terminal — Implementation Plan

Status: **planned, not yet implemented**. This document is the design and delivery plan for adding an inline terminal to KubeSpark without disturbing the existing GPUI architecture, themes or kube auth flows.

## Goals

- An **inline terminal dock** inside the main KubeSpark window — no external terminal app or window switch required.
- **Pod shell sessions** through the Kubernetes API: interactive TTY exec into any container of a running Pod, using the same kubeconfig/cloud exec credentials (EKS, GKE, AKS, local kubeconfig) as the rest of the app.
- **Local shell sessions** in the current machine's default shell, opened on demand.
- **Multiple tabs** with per-tab title, target (context / namespace / pod / container or local), status and close button; a collapsed dock can be reopened from the toolbar, Command Palette and inspector.
- Native feel: code font from Settings (JetBrains Mono stack, configurable size), active theme palette, real PTY semantics (colors, cursor addressing, line editing, Ctrl+C, resize), scrollback, copy/paste and mouse-wheel scrolling.

Non-goals for the first release: remote host SSH, node SSH by default, terminal multiplexing/splits inside the dock, Windows ConPTY edge cases beyond a documented best-effort path, or persisting terminal history to disk.

## User experience

1. **Entry points**
   - Toolbar terminal button (symbol-only with tooltip) and Command Palette entries: *Open Terminal*, *New Local Terminal*, *Exec in Selected Pod*.
   - Inspector action on a Pod (and Pod container in detail): *Open Terminal*; disabled when the container is not running.
   - Dock state (open/closed, height) persisted in `settings.json`.
2. **Dock layout**
   - A resizable bottom dock inside the main content area, above the window footer; the resource table / dashboard shrinks rather than being covered.
   - Header strip: tab list (title, status dot, close ×), “+” (new local shell), split target menu, collapse chevron. When collapsed only a thin bar or toolbar icon remains.
   - Focus is explicit: clicking the terminal focuses it; a keyboard shortcut (e.g. `⌘J` / `Ctrl+J`) toggles focus/dock, and a visible “Terminal focused — press Esc twice to leave” hint appears while a raw key stream is captured.
3. **Tabs**
   - Local tab title: shell name + working directory basename.
   - Pod tab title: `pod / container` with a context badge; tooltip shows namespace, context and provider.
   - Exit shows “exited (code)” status and leaves the final screen visible until closed or restarted.

## Architecture

```
src/terminal/
  mod.rs         TerminalManager, TerminalTab, TerminalTarget, dock state
  pty.rs         Local PTY backend (portable-pty)
  remote.rs      Kubernetes exec TTY backend (kube Attach)
  emulator.rs    Terminal emulation state around alacritty_terminal
  input.rs       Key-to-bytes encoder, paste/selection handling
  tests          unit + integration tests
src/ui/
  terminal_dock.rs   GPUI header, tabs, canvas renderer, scrollbar, focus
src/settings/
  config.rs      TerminalSettings (font size, cursor, scrollback, dock height, shell)
```

### Dependencies

- `portable-pty = "0.9"` for local PTY allocation on Unix and Windows.
- `alacritty_terminal = "0.26"` for the VT parser (`vte::ansi::Processor`), `Term`, grid and scrollback data structures. Both crates are already present in the local Cargo cache; no other runtime is introduced.
- Existing `kube` / `k8s-openapi` / `tokio` / `futures` stack for remote exec.

### Backends (one trait, two implementations)

```rust
pub trait TerminalBackend: Send {
    fn write(&mut self, bytes: &[u8]) -> Result<(), TerminalError>;
    fn resize(&mut self, rows: u16, cols: u16) -> Result<(), TerminalError>;
    fn kill(&mut self) -> Result<(), TerminalError>;
    fn exit_status(&self) -> Option<TerminalExit>;
}
```

**Local PTY**
- `portable_pty::native_pty_system().openpty(PtySize)`, spawn `$SHELL` (fallback `/bin/zsh`, `/bin/bash`, `sh`; Windows: `pwsh` / `powershell.exe` / `cmd.exe`).
- Set `TERM=xterm-256color`, `COLORTERM=truecolor`, inherit environment and current working directory.
- Reader thread/task copies PTY master bytes into the emulator; writer task writes encoded input; child wait task reports exit code.

**Kubernetes pod exec (interactive TTY)**
- Reuse the existing connected `KubeClient` client and context generation guard so the session always talks to the context shown in the UI.
- Resolve the Pod and container via the existing context/namespace/pod lookup; container defaults to the first container (or the one picked in the inspector).
- Open a TTY exec with `kube::api::AttachParams`: stdin, stdout, stderr enabled, `tty: true`, `container`, and `terminal_size` channel. Use the API's exec subresource; do **not** spawn `kubectl` and do **not** interpolate names into a shell string.
- Command fallback: try `/bin/sh` with `-i` (or configurable shell); the shell is executed directly as argv, never via a host shell.
- Bridge: stdin writer receives encoded bytes; stdout reader feeds the emulator; terminal size channel forwards resize events; exit status comes from the exec `Status` channel. Errors (RBAC forbidden, container not running, no TTY support) are shown as terminal text plus a clear title-bar state.

### Emulation and rendering

- **Emulation** runs off the UI thread inside the session task. Bytes from the backend go through `vte::ansi::Processor` into `Term<TermEventListener>`. The listener updates foreground/background/title/cursor events; the grid is read by the renderer through a snapshot.
- **Coalescing**: output is appended to the emulator as it arrives, but GPUI `cx.notify()` is throttled (at most one redraw per frame) so a busy `yes` or build log cannot starve the UI.
- **Rendering** in GPUI `canvas`:
  - Paint background from the active `ThemeColors` terminal mapping (base surface, subtle selection, theme-safe ANSI 16-color palette derived from the active theme; 256-color and truecolor honored from SGR).
  - Shape runs of glyphs with the configured monospace font (row-batched shaped lines cached by content hash so idle terminals do no text shaping).
  - Draw block/bar/underline cursor with optional blink (disabled when the window is occluded or animations are off).
  - Render selection rectangles behind glyphs; scrollback offset renders only the visible viewport; wheel scrolls history and snaps back to live output when scrolled to the bottom.
  - Copy (⌘C / Ctrl+Shift+C) and paste (⌘V / Ctrl+Shift+V) use GPUI clipboard; select-to-copy is optional.
- **Input**: a focused handler encodes text input, Enter, Tab, Backspace, Escape, arrows, Home/End, PageUp/PageDown, Insert/Delete, F1–F12, Ctrl+letter control codes and Alt/meta prefixes per xterm rules. IME composition follows GPUI's input handler; bracketed paste is used when the application enables it. Ctrl+C sends `0x03` to the PTY, not a copy, unless there is an active selection.
- **Resize**: canvas bounds + measured cell size produce `rows × cols`; changes are debounced (~50 ms) and forwarded to `resize`, which updates the emulator grid and the backend PTY/exec size. Clamp to at least 1×1 and cap to the backend's accepted range.

### App integration

- `TerminalManager` lives in `KubeSparkApp` next to existing overlay/watcher state: `tabs: Vec<TerminalTab>`, `active_tab`, `dock_open`, `dock_height`, `focused`.
- `TerminalTab` owns an `Arc<TerminalSession>` (emulator behind a lock or message channel), metadata and status; the manager exposes create/close/focus/resize/kill methods that notify GPUI.
- Sessions are tied to a `context_generation`. Switching context closes or prompts to close remote tabs from the old context; local tabs survive if desired. Closing a tab kills the child/exec stream and joins the tasks. `cleanup_on_quit` kills all local children and cancels remote streams before exit.
- Dock rendering is a sibling of the main content region in `render`; the existing detail inspector stays on the right. No changes to overlay state machine are required except a `Terminal` focus guard for modal dialogs.
- Settings: add `TerminalSettings` (font size fallback to code font, cursor shape `Block`/`Bar`/`Underline`, cursor blink, scrollback lines 1k–100k default 10k, default shell for local tabs, dock height, confirm-on-close for running sessions). Expose in Settings → Editor/Terminal.

### Security and lifecycle

- No new auth path: remote sessions reuse the already-authenticated Kubernetes client, including EKS/GKE/AKS exec credential plugins. TLS and RBAC enforcement remain on the API server; forbidden exec calls surface as a readable error.
- Never pass pod/container/namespace names through a local shell; they are API parameters. Local shell is spawned with argv only.
- Do not log terminal input/output to app logs; debug logs only record session lifecycle (target, size, exit code).
- Only remote tabs are shown as closing on context change; killing clears the terminal emulator and drops scrollback buffers. Enforce a maximum tab count (e.g. 12) and cap scrollback memory per tab.
- Remote exec streams are cancelled on tab close, app quit and context switch; local PTY child processes receive SIGHUP/terminate and are reaped to avoid zombies.
- No credentials or tokens are ever rendered into terminal output by the app itself.
- Clipboard access is user-initiated only; paste is sent verbatim as bytes to the PTY (bracketed when requested).

## Testing and verification

- **Unit tests** (no window/network): ANSI parsing through the emulator (SGR colors, cursor movement, clear, scrollback), resize clamping, key encoding table (control/alt/arrow/function keys), scrollback ring limits, target/command construction for pod exec, shell fallback selection, selection extraction.
- **PTY integration tests**: spawn `sh -c 'printf …'` or `cat` through the local backend, feed bytes, assert emulator grid output and exit status; resize an interactive child and verify `stty size` reports the new dimensions.
- **Remote exec**: test against a fake/discovery mock for command construction and error mapping; optional live-cluster test behind an ignored/env-gated test (exec `/bin/sh -c 'tty'` in a running pod) consistent with the existing live integration test style.
- **GPUI driver verification**: open the dock via Command Palette/toolbar, type a local shell command and screenshot; open a Pod terminal in the live cluster and confirm output/resize/copy; test theme switch (light/dark/comfort themes) and collapsed sidebar.
- **Quality gates**: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --lib`, screenshot refresh for docs.

## Delivery milestones

1. **M1 — Local PTY dock**: new settings struct, `TerminalManager`, local PTY backend, emulator + canvas rendering, keyboard input, toolbar/Command Palette entry, close/quit cleanup, tests.
2. **M2 — Pod exec TTY**: Kubernetes exec backend, context-generation guard, container selection, resize and exit status, error states; open from inspector and palette.
3. **M3 — Everyday ergonomics**: tabs, scrollback/search-less navigation, copy/paste, selection, cursor blink/preferences, dock resize persistence, settings UI.
4. **M4 — Polish & docs**: provider badges on remote tabs, confirm-on-close for running sessions, light/comfort theme color validation, README/UI_FEATURES/docs screenshots and this plan marked implemented.

## Open decisions

- Confirm the dock should be a bottom panel shared across views (recommended) versus a tab inside the resource content area.
- Confirm whether closing a tab with a running command should always prompt (recommended) or follow a setting.
- Confirm which local shell is preferred on macOS/Linux when `$SHELL` is unset, and whether Windows support ships in M1 or a later milestone.
