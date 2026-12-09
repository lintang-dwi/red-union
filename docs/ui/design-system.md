# Red Union — UI/UX Design System & Interface Specification

## 1. Visual Direction & Identity

Red Union's interface is anchored in the **original red/black Red Union dashboard**, refined with **flat, clean, uncluttered surfaces** for high operational clarity.

### Core Aesthetic Principles
1. **Industrial Hosting Character**: Recognizably Red Union—high-contrast black/charcoal navigation chrome, decisive red accents, crisp rectangular geometry, and hosting-first operational density.
2. **Flat & Uncluttered**: Pure flat surfaces (black/charcoal, white, neutral gray) with generous whitespace and clear alignment. Use 1px hairline borders and horizontal rules for hierarchy instead of heavy drop shadows or deeply nested boxes.
3. **High Scanability**: Operators managing ~10 VPSs must be able to read node health, active jobs, service status, and alerts in under 2 seconds.
4. **Accessible & Responsive**: WCAG AA contrast across all light and dark surfaces, full keyboard navigation, and clean reflow across desktop, tablet, and mobile viewports.

### Strict Visual Anti-Patterns (Never Use)
- **No orange accents** anywhere in branding, primary buttons, charts, or active states.
- **No concrete texture, grain, noise, gradients-as-decoration, or photographic backgrounds**.
- **No generic pastel SaaS / project-management styling** (avoid bubbly rounded cards, soft purple/blue gradients, or playful illustrations).
- **No decorative clutter** (avoid unnecessary nested boxes, drop shadows, or redundant chrome).

---

## 2. Color System (`frontend/src/design-system/tokens.css`)

### Palette Architecture
- **Sidebar & Structural Dark Chrome**: Flat charcoal/black (`#111214` / `#181A1D`).
- **Main Content Canvas**: Clean flat light neutral (`#F5F6F8`) with pure white (`#FFFFFF`) primary data surfaces.
- **Brand Accent**: Strong Red Union brand red (`#D92626`) for primary actions, active navigation bar/indicator, and brand mark.
- **Semantic Status**: Strictly reserved for operational state—Green (healthy), Amber (warning/retrying), Red (critical/failed).

```css
:root {
  /* Brand Accent — Red Union brand red */
  --color-brand-primary: #d92626;
  --color-brand-hover: #b91c1c;
  --color-brand-active: #991b1b;
  --color-brand-subtle: #fef2f2;
  --color-brand-border: #fecaca;

  /* Dark Structural Chrome (Sidebar & Brand Header) */
  --color-chrome-bg: #111214;
  --color-chrome-surface: #1a1c20;
  --color-chrome-hover: #24272d;
  --color-chrome-border: #2a2e35;
  --color-chrome-text: #f3f4f6;
  --color-chrome-text-muted: #9ca3af;

  /* Light Content Surfaces */
  --color-canvas: #f4f5f7;
  --color-surface: #ffffff;
  --color-surface-subtle: #f9fafb;
  --color-border: #e2e5ea;
  --color-border-strong: #cbd2d9;

  /* Text Hierarchy (Light Surface — WCAG AA verified) */
  --color-text-primary: #111827;   /* >16:1 on #FFFFFF */
  --color-text-secondary: #4b5563; /* >7:1 on #FFFFFF */
  --color-text-muted: #6b7280;     /* >4.6:1 on #FFFFFF */

  /* Semantic Status Colors */
  --color-status-healthy: #15803d;
  --color-status-healthy-bg: #f0fdf4;
  --color-status-healthy-border: #bbf7d0;

  --color-status-warning: #b45309;
  --color-status-warning-bg: #fffbeb;
  --color-status-warning-border: #fde68a;

  --color-status-critical: #b91c1c;
  --color-status-critical-bg: #fef2f2;
  --color-status-critical-border: #fecaca;

  --color-status-info: #1f2937;
  --color-status-info-bg: #f3f4f6;
  --color-status-info-border: #d1d5db;

  /* Geometry & Elevation (Flat) */
  --radius-none: 0px;
  --radius-sm: 2px;
  --radius-md: 4px;
  --radius-lg: 6px;
  --shadow-none: none;
  --shadow-popover: 0 2px 8px rgba(17, 18, 20, 0.08); /* Menus/modals only */

  /* Spacing Scale (4px base) */
  --space-1: 4px;
  --space-2: 8px;
  --space-3: 12px;
  --space-4: 16px;
  --space-5: 20px;
  --space-6: 24px;
  --space-8: 32px;

  /* Layout Dimensions */
  --sidebar-width: 248px;
  --sidebar-collapsed-width: 64px;
  --topbar-height: 56px;
  --content-max-width: 1440px;
}
```

---

## 3. Typography (`frontend/src/design-system/typography.css`)

- **Primary UI Font**: Clean geometric/grotesque sans-serif (`Inter`, `IBM Plex Sans`, or system sans stack).
- **Monospace Font**: `JetBrains Mono`, `IBM Plex Mono`, or `ui-monospace` — mandatory for IP addresses, hostnames, UUIDs, package versions, paths, service units, and job logs.
- **Tabular Numerals**: Apply `font-variant-numeric: tabular-nums` to all KPIs, CPU/RAM/disk percentages, timestamps, and table numbers so live SSE updates never cause layout jitter.

| Token | Size / Line-Height | Weight | Usage |
|---|---|---|---|
| `--text-page-title` | `24px / 32px` | `700` | Primary page heading (e.g., `Dashboard`, `Servers`) |
| `--text-section-title` | `16px / 24px` | `600` | Section headers (`Active Jobs`, `System Monitoring`) |
| `--text-kpi-value` | `28px / 34px` | `700` | Primary metric figures (tabular-nums) |
| `--text-label-eyebrow` | `11px / 16px` | `600` | Uppercase tracked section/metric labels (`letter-spacing: 0.06em`) |
| `--text-body` | `14px / 20px` | `400` | Standard UI text, descriptions, table cells |
| `--text-body-strong` | `14px / 20px` | `600` | Emphasized names (hostnames, service names) |
| `--text-meta` | `12px / 16px` | `400` | Timestamps, secondary metadata, helper hints |
| `--text-code` | `13px / 18px` | `500` | Monospace identifiers, versions, paths, log lines |

---

## 4. App Shell & Navigation Architecture

```text
┌───────────────────┬──────────────────────────────────────────────────────────┐
│  [■] RED UNION    │  Node Context: [ All Nodes (10) ▾ ]     [+ Job] [Admin]  │
│  ───────────────  ├──────────────────────────────────────────────────────────┤
│  OVERVIEW         │  Dashboard                                               │
│  ▌ Dashboard      │  Fleet overview, monitoring, active jobs, and activity   │
│    Servers        │                                                          │
│    Monitoring     │  ┌──────────┐ ┌──────────┐ ┌──────────┐ ┌──────────┐     │
│                   │  │ NODES    │ │ HEALTHY  │ │ ACTIVE   │ │ ALERTS   │     │
│  INFRASTRUCTURE   │  │ 10 / 10  │ │ 9        │ │ 2 Jobs   │ │ 1 Warn   │     │
│    Software Center│  └──────────┘ └──────────┘ └──────────┘ └──────────┘     │
│    PHP Runtimes   │                                                          │
│    Web Servers    │  ┌──────────────────────────────┐ ┌────────────────────┐ │
│    Databases      │  │ System Monitoring (CPU/RAM)  │ │ Active Jobs (SSE)  │ │
│    Websites (P2)  │  │ [Flat crisp line chart]      │ │ • php-8.3 install  │ │
│                   │  └──────────────────────────────┘ │ • nginx reload     │ │
│  OPERATIONS       │                                   └────────────────────┘ │
│    Jobs           │  ┌─────────────────────────────────────────────────────┐ │
│    Settings       │  │ Recent Activity / Audit Log                         │ │
│                   │  └─────────────────────────────────────────────────────┘ │
└───────────────────┴──────────────────────────────────────────────────────────┘
```

### Navigation Rules
1. **Dark Sidebar (`#111214`)**: Fixed left sidebar on desktop (`248px`), slide-over drawer on mobile/tablet (`< 1024px`).
2. **Active Indicator**: `3px` solid Red Union brand red (`#D92626`) left accent bar + `#1A1C20` background highlight + crisp white text.
3. **Top Context Bar (`56px`, `#FFFFFF` with `1px solid #E2E5EA` bottom border)**:
   - Global **Node Selector** dropdown (switch between `All Nodes`, `Master (Local)`, or any enrolled `Agent VPS`—clearly badged as `MASTER` vs `AGENT`).
   - Quick status indicator for running background jobs (links to Jobs view).
   - Authenticated user / RBAC role badge and sign-out action.

---

## 5. Core UI Components (`frontend/src/components/`)

| Component | Visual Spec |
|---|---|
| **Buttons** | Flat, `4px` radius, `36px` standard height (`32px` compact in tables). Primary: `#D92626` bg / `#FFFFFF` text. Secondary: `#FFFFFF` bg / `1px solid #CBD2D9` / `#111827` text. Dark/Neutral: `#111214` bg / `#FFFFFF` text. Danger Destructive: `#B91C1C` with explicit confirmation modal. |
| **KPI Metric Strip** | Flat white surface, `1px solid #E2E5EA` border, optional `3px` top accent rule for critical/active state, uppercase eyebrow label, bold tabular number, single concise sub-label. |
| **Data Table** | Flat white container, `1px` outer border, sticky uppercase `11px` header row (`#F9FAFB`), `44px` row height, `1px` horizontal row dividers, no zebra-striping unless dense, inline status badge, right-aligned numeric columns and actions. |
| **Status Badges** | Flat pill or rectangular tag (`2px` radius) with 1px border + 6px status dot + text label (never color-alone): `Healthy` (green), `Warning / Retrying` (amber), `Critical / Failed` (red), `Queued / Dispatched` (neutral dark). |
| **Job Progress Drawer / View** | Live SSE-powered timeline showing state transitions (`queued -> dispatched -> running -> succeeded/failed`), target node badge (`MASTER LOCAL` vs `AGENT`), operation name, typed parameters (sanitized), duration, and monospace bounded log viewer (`#111214` surface, `#F3F4F6` text). |
| **Source Trust Badge** | Mandatory in Software Center before install: `Official OS` (green/neutral), `Vendor Repo` (neutral dark), `Community` (amber), `Custom` (amber/red warning). |
| **Modals & Confirmations** | Flat white dialog, dark translucent backdrop (`rgba(17,18,20,0.55)`), `4px` radius, clear action title, target node + operation summary, explicit typed confirmation for destructive operations (uninstall, drop DB, revoke Agent). |

---

## 6. Key Module Layouts

### 6.1 Dashboard (`/`)
Retains the original Red Union hosting-focused overview with flat cleanliness:
1. **Fleet Summary KPI Row**: Total Nodes (Master + Agents), Online/Degraded count, Active Jobs, Critical Alerts.
2. **Server Overview Table**: Hostname, Role (`Master` / `Agent`), OS (`Ubuntu 22.04/24.04`), CPU/RAM/Disk inline flat progress bars, Last Heartbeat, Status.
3. **System Monitoring Panel**: Clean flat line/area charts (dark neutral + red accent line, crisp gridlines, no heavy fills) for CPU, Memory, Disk, and Load Average.
4. **Active Jobs & Recent Activity Split**: Live running jobs on the left (SSE progress) and recent audit trail entries on the right.

### 6.2 Servers (`/servers`)
- Node inventory table with filter by role/status/tag.
- **Enroll Agent** flow: generates a short-lived, single-use enrollment token and displays safe installation instructions (never arbitrary `curl | bash` from UI), with expiry countdown and revocation controls.
- Node Detail view: Capabilities, installed runtimes, systemd services status, resource telemetry, and node-scoped jobs.

### 6.3 Software Center (`/software-center`)
- Categorized catalog: `PHP`, `Web Servers`, `Databases` (and later runtimes in Phase 4).
- Each software card/row shows: Package name, Version, **Source & Publisher** (explicitly labeled `Official`, `Vendor`, `Community`, `Custom`), OS compatibility status for the selected node, verification method (`APT signed-by` / `Checksum`), and Install/Update/Uninstall action.
- Pre-install confirmation modal displays exact target node, repository profile, package list, and service name before dispatching a typed job.

### 6.4 PHP Runtimes (`/php`)
- Side-by-side list of installed PHP versions (`8.1`, `8.2`, `8.3`, etc.) per node.
- Per-version controls: PHP-FPM service status (`start` / `stop` / `reload` / `restart`), installed extensions manager, and per-version configuration summary.

### 6.5 Web Servers (`/webservers`)
- Nginx (MVP) and Apache (separate adapter) management per node.
- Service state, config validation trigger (`Test Config` -> `nginx -t`), safe reload action, and last validation timestamp/result.

### 6.6 Databases (`/databases`)
- MySQL / MariaDB engine status per node.
- Tabbed management for **Databases** (create/inspect/drop) and **Database Users** (create/grants/rotate password/remove) — clearly indicating that data resides locally on the selected node.

### 6.7 Jobs & Audit (`/jobs`)
- Real-time job queue and history filterable by status (`queued`, `dispatched`, `running`, `succeeded`, `failed`, `waiting_retry`, `cancelled`), target node, operation type, and actor.
- Clicking any job opens the structured Job Detail view (UUID, idempotency key, timestamps, parameters, structured output, safe error summary).

### 6.8 Websites (`/websites` — Phase 2)
- Site & domain inventory, per-site Linux user, document root, assigned web server vhost, assigned PHP version & isolated FPM pool, SSL status, and logs.

### 6.9 Settings (`/settings`)
- Administrators & RBAC roles, active sessions, Agent security & certificate rotation status, software repository profiles, and audit log viewer.

---

## 7. Responsive & Accessibility Checklist

- **Breakpoints**:
  - Desktop wide: `>= 1280px` (fixed sidebar, 4-column KPI strip, 2-column monitoring/jobs grid)
  - Desktop compact: `1024px – 1279px` (fixed sidebar, 2-column KPI strip)
  - Tablet / Mobile: `< 1024px` (off-canvas sidebar drawer, single-column stacked panels, horizontally scrollable data tables with sticky first column)
- **Keyboard & Focus**: Visible `2px solid #D92626` (offset `2px`) focus ring on all interactive controls; `Esc` closes modals/drawers.
- **Empty, Loading, Error States**:
  - Loading: Crisp flat skeleton bars (no flashy shimmer gradients).
  - Empty: Concise title + 1-sentence guidance + primary CTA where applicable.
  - Error: Semantic red alert banner displaying structured safe error message + Job ID / Request ID for troubleshooting.
