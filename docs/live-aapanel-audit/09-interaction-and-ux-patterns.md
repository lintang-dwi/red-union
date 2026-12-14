# 09 — Interaction and UX Patterns (Live aaPanel 8.0.8)

1. **Modal Architecture**: All installed applications open via **App Store → Installed → `Setting`** in a tabbed modal (`.n-dialog` / `.n-modal` Naive UI for App Store & modern apps; `.layui-layer` for PHP).
2. **Service Controls**: Consistent `Current state：Start` + `Stop` / `Restart` / `Reload` + `Alert me when status stops` + `Daemon` (1-min check).
3. **Inline Guidance**: Every optimization field includes unit and helper text; `Save` and `Restart` are separate actions.
4. **Log Viewers**: Inline preformatted viewer with line-count radios (`50`, `100`, `500`, `All`) and `Empty log` action.
