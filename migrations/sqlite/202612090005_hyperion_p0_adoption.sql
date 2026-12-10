-- Hyperion P0 adoption: job progress/log_tail and tamper-evident BLAKE3 audit chain.

ALTER TABLE jobs ADD COLUMN step_label TEXT NOT NULL DEFAULT '';
ALTER TABLE jobs ADD COLUMN progress_pct INTEGER NOT NULL DEFAULT 0;
ALTER TABLE jobs ADD COLUMN log_tail TEXT NOT NULL DEFAULT '';

ALTER TABLE audit_events ADD COLUMN prev_hash TEXT NOT NULL DEFAULT '';
ALTER TABLE audit_events ADD COLUMN row_hash TEXT NOT NULL DEFAULT '';
