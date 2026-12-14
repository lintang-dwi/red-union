# 33 — API Contracts

- `GET /api/v1/applications` (`ReadApplications`)
- `GET /api/v1/applications/{id}/capabilities` (`ReadApplications`)
- `GET /api/v1/applications/{id}/status?node_id=...` (`ReadApplications`)
- `GET /api/v1/applications/{id}/health?node_id=...` (`ReadApplications`)
- `GET /api/v1/applications/{id}/logs?node_id=...&type=...&q=...` (`ManageApplicationConfig`)
- `GET/PUT /api/v1/applications/{id}/config?node_id=...` (`ManageApplicationConfig`)
- `POST /api/v1/applications/{id}/config/validate?node_id=...` (`ManageApplicationConfig`)
- `GET /api/v1/applications/{id}/config/history?node_id=...` (`ManageApplicationConfig`)
- `POST /api/v1/applications/{id}/config/restore?node_id=...` (`ManageApplicationConfig`)
