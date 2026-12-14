# 08 — Infrastructure UI Analysis (Website, Databases, Files, Settings)

## 1. Website (`/site/php`)
Screenshots: `screenshots/11-website-list-detail.png`, `screenshots/12-website-settings-modal.png`.

- **Top Project-Type Tabs**: `PHP Project`, `Node.js Project`, `Proxy Project`, `Go Project`, `Python Project`, `All Projects`.
- **Toolbar & Filters**: `Add site`, `Advanced Setup`, `Statistics`, `Nginx 1.30.6`, `All categories` dropdown, `Domain or Remarks` search, batch actions (`Please choose` + `Execute`), pagination (`10 / page`, `Total 44`).
- **Table Columns**: Checkbox, `Site name` (clickable domain + remarks), `Status`, `Backup / Restore`, `Quick action` (PHP version button), `Expiration`, `SSL`, `Requests`, `WAF`, `Operate` (`Conf`, `Log`).
- **Site Settings Modal (`Conf`, 16 Tabs)**: `Domain Manager`, `Directory`, `Limit access`, `URL rewrite`, `Default document`, `Config`, `SSL`, `PHP version`, `Web Server`, `Git Manager`, `Composer`, `Redirect`, `Reverse proxy`, `Hotlink Protection`, `Maintenance Mode`, `Response log`.
- **Add Site Modal**: Not captured in live browser due to subagent quota (`429`); marked UNVERIFIED.

## 2. Databases (`/database/mysql`)
Screenshot: `screenshots/13-databases-list-detail.png`.

- **Top DB-Engine Tabs**: `MySQL`, `SQLServer`, `MongoDB`, `Redis`, `PgSQL`.
- **Toolbar & Filters**: `Auto Backup Database` toggle, `Add DB`, `Root password`, `phpMyAdmin`, `Remote DB`, `Advanced Setup`, `Sync all`, `Get DB from server`, `Recycle Bin`, `Mysql 5.7.44`, `All` filter, `Database search`, batch actions, pagination (`20 / page`, `Total 45`).
- **Table Columns**: Checkbox, `Database name`, `Username`, `Password` (`**********` + `Copy`), `Quota`, `Backup`, `Location` (`Localhost`), `Note`, `Operate` (`phpMyAdmin`, `Permission`, `Tools`, `Password`, `Delete`).
- **Add DB Modal**: Not captured in live browser due to subagent quota (`429`); marked UNVERIFIED.

## 3. Files (`/files`)
Screenshot: `screenshots/14-files-manager.png`.

- **Navigation & Search**: `Root dir / www` breadcrumb, `Search Files` (`Include subdir`).
- **Toolbar**: `Upload`, `Remote Download`, `New`, `Search File Content`, `File Operations`, `Backup PMSN`, `Recycle Bin`.
- **Table Columns**: Checkbox, `File Name`, `Protected`, `PMSN/Owner` (`755 / root`, `700 / www`), `Size` (`Calculate` for directories), `Modified Time`, `Ps`, `Operation`.
- **Footer**: Directory/file count + `Calculate`, pagination (`100 / page`).

## 4. Settings (`/setting/all`)
Screenshot: `screenshots/10-settings.png` — panel port, security entrance, credentials, timeout, API.
