# Quick Start: KubeSpark Settings

## Opening Settings

**Keyboard Shortcut:**
- macOS: `Cmd + ,`
- Linux/Windows: `Ctrl + ,`

**Menu:** `KubeSpark > Settings…` (there is no gear button in the title bar)

**First Time:**
Settings will be created at `~/.config/kubespark/settings.json` (macOS: `~/Library/Application Support/kubespark/settings.json`, Windows: `%APPDATA%\\kubespark\\settings.json`) with sensible defaults.

## Quick Configuration

### Enable/Disable Translucent Sidebar

1. Open Settings (`Cmd+,`) on the **Appearance** tab
2. Under **Sidebar**, toggle "Translucent sidebar"
3. It respects system Reduce Transparency; blur intensity and opacity remain available in `settings.json` under `appearance.blur_intensity` and `appearance.glass_opacity`

### Change Theme (17 built-in)

1. Open the Settings window (`Cmd+,` / `Ctrl+,` or `KubeSpark > Settings…`) on the **Appearance** tab
2. **System** follows macOS/Linux appearance by default. Every theme is also shown as a miniature window preview — sidebar, title bar, content card and status tiles. Click any card to apply immediately; the selected card gets an accent border and check mark.
3. Or use `View > Next Theme` (`⌥⌘T` / `Ctrl+Alt+T`) to cycle palettes

### Configure Kubernetes Auto-Refresh

1. Settings → **Kubernetes** tab
2. Choose Off, 5s, 15s, 30s or 60s in **Auto-refresh interval** (default: 30s)
3. Toggle **Show system namespaces**, **Read-only mode**, **Background GPU idle watcher** or **Auto-reload kubeconfig** in the same card
4. Watch mode and other advanced fields remain available in `settings.json`

### Customize Fonts

UI and code font sizes are stored in `settings.json` (`appearance.ui_font_size`, `appearance.code_font_size`) and are not exposed in the Settings window.

### Editor Settings (YAML Manifest Editor)

1. Settings → **Editor** tab
2. Toggle **Line numbers**, **Word wrap** and **Show whitespace**
3. Toggle **Remember window** under **Window**; the same tab lists platform-aware keyboard shortcuts
4. Syntax highlighting, YAML validation, tab size and spaces versus tabs remain available in `settings.json` under `editor`
5. **Completion**: Kubernetes-aware completions always active in manifest editor — `Ctrl+Space` reopens menu

### Keyboard Shortcuts (Global)

| Action | macOS | Linux/Windows |
|--------|-------|---------------|
| Open Settings | `Cmd+,` | `Ctrl+,` |
| Command Palette | `⇧⇧` or `⌘K` | `⇧⇧` or `Ctrl+K` |
| Apply Manifest | `⌘↵` | `Ctrl+↵` |
| Show YAML Completions | `Ctrl+Space` | `Ctrl+Space` |
| Close Dialog/Editor | `Esc` | `Esc` |

## Settings File Location

**Path:** `~/.config/kubespark/settings.json`

**Manual Edit:**
```bash
# Open in your editor
code ~/.config/kubespark/settings.json
```

**Backup:**
```bash
# Create backup
cp ~/.config/kubespark/settings.json ~/.config/kubespark/settings.backup.json
```

**Reset to Defaults:**
- Option 1: Click "Reset to Defaults" in the Settings footer (available on every tab)
- Option 2: Delete the file and restart: `rm ~/.config/kubespark/settings.json`

## Example Configuration

```json
{
  "appearance": {
    "glassomorphism_enabled": true,
    "blur_intensity": 30.0,
    "glass_opacity": 0.9,
    "theme": "Dark",
    "ui_font_size": 14.0,
    "code_font_size": 13.0
  },
  "kubernetes": {
    "auto_refresh_interval": 60,
    "watch_mode_enabled": true,
    "show_system_namespaces": true
  },
  "observability": {
    "auto_discover": true,
    "direct_pod_scrape": true,
    "refresh_seconds": 10
  },
  "editor": {
    "syntax_highlighting": true,
    "show_line_numbers": true,
    "tab_size": 2,
    "use_spaces": true,
    "yaml_validation": true,
    "word_wrap": false,
    "show_whitespace": false
  },
  "window": {
    "remember_window_state": true,
    "start_fullscreen": false,
    "transparent_titlebar": true,
    "show_status_bar": true
  }
}
```

## Troubleshooting

**Settings won't save?**
```bash
# Check permissions
ls -la ~/.config/kubespark/
# Should be writable by your user
```

**Want to start fresh?**
```bash
# Delete settings file
rm ~/.config/kubespark/settings.json
# Restart application - defaults will be recreated
```

**Settings not applying?**
- Close and reopen settings panel
- Some settings may require app restart (window settings)

## Tips

1. **Glassomorphism Performance**: If UI feels slow, reduce blur intensity or disable glassomorphism
2. **Auto-Refresh**: Set to 0 to disable and reduce API calls
3. **Watch Mode**: More efficient than polling, but requires cluster support
4. **Font Sizes**: Adjust for accessibility or screen size preferences
5. **Animations**: Disable for a snappier feel or accessibility needs
6. **YAML Completions**: In Create Resources / Edit YAML, type to trigger suggestions; `Ctrl+Space` reopens; `Esc` closes menu then modal

## See Also

- Full documentation: [SETTINGS.md](SETTINGS.md)
- Implementation details: [IMPLEMENTATION_SUMMARY.md](IMPLEMENTATION_SUMMARY.md)
- Architecture: [docs/architecture.html](docs/architecture.html)