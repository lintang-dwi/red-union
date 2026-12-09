---
trigger: always_on
description: Vue 3 frontend architecture and Red Union red/black flat design system rules.
---

# Frontend & UI Design Rules — Red Union

## 1. Visual Identity (Strict)

Red Union's UI is defined by the **original red/black Red Union dashboard**, refined to be **flat, clean, and uncluttered**.

1. **Palette**:
   - Primary brand accent: **Red Union brand red** (`#D92626`, token `--color-brand-primary`; see `docs/ui/design-system.md`).
   - Core surfaces: **Flat black/charcoal** (sidebar, dark structural chrome), **pure white**, and **neutral grays** (content canvas, cards, dividers).
   - Semantic status colors: **Green** (healthy/running), **Amber** (warning/degraded/retrying), **Red** (critical/failed/stopped).
2. **Forbidden visual patterns**:
   - **NO orange accent** anywhere in the brand or primary UI.
   - **NO concrete texture, grain, noise, gradients-as-decoration, or photographic backgrounds**.
   - **NO generic project-management / SaaS pastel dashboard aesthetic** (do not dilute the industrial hosting-panel character).
   - **NO excessive nested cards, heavy drop shadows, or decorative visual clutter**.
3. **Geometry & typography**:
   - Deliberate rectangular geometry (crisp, restrained border radii, e.g., `2px–6px`), clear alignment, and 1px hairline borders/separators where they clarify hierarchy.
   - Bold, scannable typography with clear hierarchy between page titles, section labels, KPI metrics, tabular data (`font-variant-numeric: tabular-nums`), and supporting metadata.
4. **Accessibility & responsiveness**:
   - WCAG AA contrast (at least 4.5:1 for normal text, 3:1 for large text/UI icons) is mandatory across dark and light surfaces.
   - Full keyboard navigation, visible focus rings, and responsive layouts from desktop down to tablet/mobile viewports.

## 2. Frontend Architecture

1. **Stack**: Vue 3 (`<script setup lang="ts">`), TypeScript (strict mode), Vite static build, Vue Router, Pinia (and/or TanStack Query for Vue for server-state caching), Lucide icons.
2. **Custom CSS design system**: Define all visual primitives in `frontend/src/design-system/` (`tokens.css`, `typography.css`, `components.css`). Avoid hardcoding hex colors or arbitrary spacing inside feature components—always reference CSS custom properties (`var(--color-*)`, `var(--space-*)`).
3. **Module organization**:
   - Shared UI primitives: `frontend/src/components/{ui,layout,navigation,data-table}/`
   - Product modules: `frontend/src/modules/{dashboard,servers,software-center,php,webservers,databases,websites,monitoring,jobs,settings}/`
   - API clients & SSE streams: `frontend/src/services/`
   - Domain TypeScript types: `frontend/src/types/`
4. **Static deployment**: The frontend must build cleanly with `npm run build` into static assets served by Nginx. Never introduce SSR or Node.js server runtime dependencies.
5. **UX states**: Every view and data table must handle loading, empty, error (with safe backend messages), and live job-progress states cleanly.
