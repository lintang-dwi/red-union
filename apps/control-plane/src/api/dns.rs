//! Optional DNS zone, record management, and provider abstraction (BIND / PowerDNS).

use axum::extract::{Path, State};
use axum::Json;
use chrono::Utc;
use red_union_auth::Permission;
use red_union_core::ServiceRole;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::api::auth::AuthUser;
use crate::api::error::ApiError;
use crate::app::AppState;

/// Isolated DNS provider abstraction for configuration generation and validation.
#[allow(dead_code)]
pub trait DnsProvider: Send + Sync {
    fn provider_name(&self) -> &'static str;
    fn validate_zone(&self, zone: &str, primary_ns: &str, ttl: u32) -> Result<(), String>;
    fn render_zone_config(&self, zone: &DnsZoneRecord, records: &[DnsRecordItem]) -> String;
}

/// BIND9 zone file generator (config-generation abstraction; requires local `named-checkzone` on target node).
pub struct BindProvider;

impl DnsProvider for BindProvider {
    fn provider_name(&self) -> &'static str {
        "bind9"
    }

    fn validate_zone(&self, zone: &str, primary_ns: &str, ttl: u32) -> Result<(), String> {
        if zone.is_empty() || primary_ns.is_empty() || !(60..=86400).contains(&ttl) {
            return Err("invalid zone, primary_ns, or TTL (60..=86400)".to_string());
        }
        Ok(())
    }

    fn render_zone_config(&self, zone: &DnsZoneRecord, records: &[DnsRecordItem]) -> String {
        let mut out = format!(
            "$TTL {}\n@ IN SOA {} {} (1 3600 600 604800 300)\n",
            zone.ttl, zone.primary_ns, zone.admin_email
        );
        for rec in records {
            out.push_str(&format!(
                "{} {} IN {} {}\n",
                rec.name, rec.ttl, rec.record_type, rec.value
            ));
        }
        out
    }
}

/// PowerDNS zone adapter (config-generation abstraction).
#[allow(dead_code)]
pub struct PowerDnsProvider;

impl DnsProvider for PowerDnsProvider {
    fn provider_name(&self) -> &'static str {
        "powerdns"
    }

    fn validate_zone(&self, zone: &str, primary_ns: &str, ttl: u32) -> Result<(), String> {
        BindProvider.validate_zone(zone, primary_ns, ttl)
    }

    fn render_zone_config(&self, zone: &DnsZoneRecord, records: &[DnsRecordItem]) -> String {
        serde_json::json!({
            "name": zone.zone,
            "kind": "Native",
            "nameservers": [zone.primary_ns],
            "records": records,
        })
        .to_string()
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DnsZoneRecord {
    pub id: String,
    pub node_id: String,
    pub zone: String,
    pub primary_ns: String,
    pub admin_email: String,
    pub ttl: i64,
    pub sync_status: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DnsRecordItem {
    pub id: String,
    pub zone_id: String,
    pub name: String,
    pub record_type: String,
    pub value: String,
    pub ttl: i64,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateDnsZoneRequest {
    pub node_id: Uuid,
    pub zone: String,
    pub primary_ns: String,
    pub admin_email: String,
    pub ttl: Option<u32>,
}

#[derive(Debug, Deserialize)]
pub struct CreateDnsRecordRequest {
    pub name: String,
    pub record_type: String,
    pub value: String,
    pub ttl: Option<u32>,
}

#[derive(Debug, Serialize)]
pub struct DnsZonesResponse {
    pub zones: Vec<DnsZoneRecord>,
}

#[derive(Debug, Serialize)]
pub struct DnsRecordsResponse {
    pub records: Vec<DnsRecordItem>,
}

pub async fn list_zones(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
) -> Result<Json<DnsZonesResponse>, ApiError> {
    principal.require(Permission::ReadFleet)?;
    let rows = sqlx::query(
        "SELECT id, node_id, zone, primary_ns, admin_email, ttl, sync_status, created_at, updated_at
         FROM dns_zones ORDER BY zone ASC",
    )
    .fetch_all(&state.db)
    .await?;

    let zones = rows
        .into_iter()
        .map(|r| DnsZoneRecord {
            id: r.get("id"),
            node_id: r.get("node_id"),
            zone: r.get("zone"),
            primary_ns: r.get("primary_ns"),
            admin_email: r.get("admin_email"),
            ttl: r.get("ttl"),
            sync_status: r.get("sync_status"),
            created_at: r.get("created_at"),
            updated_at: r.get("updated_at"),
        })
        .collect();

    Ok(Json(DnsZonesResponse { zones }))
}

pub async fn create_zone(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Json(req): Json<CreateDnsZoneRequest>,
) -> Result<Json<DnsZoneRecord>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;

    let caps = red_union_database::get_node_capabilities(&state.db, req.node_id).await?;
    if !caps.supports_role(ServiceRole::Dns) {
        return Err(ApiError::BadRequest(format!(
            "node {} does not advertise the dns service role",
            req.node_id
        )));
    }

    let ttl = req.ttl.unwrap_or(3600);
    BindProvider
        .validate_zone(req.zone.trim(), req.primary_ns.trim(), ttl)
        .map_err(ApiError::BadRequest)?;

    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();
    sqlx::query(
        "INSERT INTO dns_zones (id, node_id, zone, primary_ns, admin_email, ttl, sync_status, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'pending', ?7, ?7)",
    )
    .bind(&id)
    .bind(req.node_id.to_string())
    .bind(req.zone.trim())
    .bind(req.primary_ns.trim())
    .bind(req.admin_email.trim())
    .bind(i64::from(ttl))
    .bind(&now)
    .execute(&state.db)
    .await?;

    let _ = red_union_audit::record_event(
        &state.db,
        &principal.username,
        Some(req.node_id),
        "dns.zone.create",
        &serde_json::json!({ "zone": req.zone.trim() }),
        "succeeded",
        None,
    )
    .await;

    Ok(Json(DnsZoneRecord {
        id,
        node_id: req.node_id.to_string(),
        zone: req.zone.trim().to_string(),
        primary_ns: req.primary_ns.trim().to_string(),
        admin_email: req.admin_email.trim().to_string(),
        ttl: i64::from(ttl),
        sync_status: "pending".to_string(),
        created_at: now.clone(),
        updated_at: now,
    }))
}

pub async fn list_records(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(zone_id): Path<String>,
) -> Result<Json<DnsRecordsResponse>, ApiError> {
    principal.require(Permission::ReadFleet)?;
    let rows = sqlx::query(
        "SELECT id, zone_id, name, record_type, value, ttl, created_at
         FROM dns_records WHERE zone_id = ?1 ORDER BY record_type ASC, name ASC",
    )
    .bind(&zone_id)
    .fetch_all(&state.db)
    .await?;

    let records = rows
        .into_iter()
        .map(|r| DnsRecordItem {
            id: r.get("id"),
            zone_id: r.get("zone_id"),
            name: r.get("name"),
            record_type: r.get("record_type"),
            value: r.get("value"),
            ttl: r.get("ttl"),
            created_at: r.get("created_at"),
        })
        .collect();

    Ok(Json(DnsRecordsResponse { records }))
}

pub async fn create_record(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(zone_id): Path<String>,
    Json(req): Json<CreateDnsRecordRequest>,
) -> Result<Json<DnsRecordItem>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;

    let rtype = req.record_type.trim().to_uppercase();
    if !matches!(
        rtype.as_str(),
        "A" | "AAAA" | "CNAME" | "MX" | "TXT" | "NS" | "SRV" | "CAA"
    ) {
        return Err(ApiError::BadRequest(format!(
            "unsupported DNS record type: {rtype}"
        )));
    }
    let ttl = req.ttl.unwrap_or(3600);
    if !(60..=86400).contains(&ttl) || req.name.trim().is_empty() || req.value.trim().is_empty() {
        return Err(ApiError::BadRequest(
            "invalid record name, value, or TTL (60..=86400)".to_string(),
        ));
    }

    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();
    sqlx::query(
        "INSERT INTO dns_records (id, zone_id, name, record_type, value, ttl, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )
    .bind(&id)
    .bind(&zone_id)
    .bind(req.name.trim())
    .bind(&rtype)
    .bind(req.value.trim())
    .bind(i64::from(ttl))
    .bind(&now)
    .execute(&state.db)
    .await?;

    Ok(Json(DnsRecordItem {
        id,
        zone_id,
        name: req.name.trim().to_string(),
        record_type: rtype,
        value: req.value.trim().to_string(),
        ttl: i64::from(ttl),
        created_at: now,
    }))
}

pub async fn delete_record(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path((zone_id, record_id)): Path<(String, String)>,
) -> Result<Json<serde_json::Value>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;

    sqlx::query("DELETE FROM dns_records WHERE id = ?1 AND zone_id = ?2")
        .bind(&record_id)
        .bind(&zone_id)
        .execute(&state.db)
        .await?;

    Ok(Json(serde_json::json!({ "deleted": true })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dns_providers_validate_and_render_zone_configs() {
        let zone = DnsZoneRecord {
            id: "z1".to_string(),
            node_id: "n1".to_string(),
            zone: "example.com".to_string(),
            primary_ns: "ns1.example.com.".to_string(),
            admin_email: "admin.example.com.".to_string(),
            ttl: 3600,
            sync_status: "pending".to_string(),
            created_at: "2026-12-09T00:00:00Z".to_string(),
            updated_at: "2026-12-09T00:00:00Z".to_string(),
        };
        let records = vec![DnsRecordItem {
            id: "r1".to_string(),
            zone_id: "z1".to_string(),
            name: "@".to_string(),
            record_type: "A".to_string(),
            value: "192.0.2.1".to_string(),
            ttl: 3600,
            created_at: "2026-12-09T00:00:00Z".to_string(),
        }];

        let bind = BindProvider;
        assert_eq!(bind.provider_name(), "bind9");
        assert!(bind
            .validate_zone("example.com", "ns1.example.com.", 3600)
            .is_ok());
        assert!(bind.validate_zone("", "ns1.example.com.", 10).is_err());
        assert!(bind
            .render_zone_config(&zone, &records)
            .contains("IN A 192.0.2.1"));

        let pdns = PowerDnsProvider;
        assert_eq!(pdns.provider_name(), "powerdns");
        assert!(pdns
            .validate_zone("example.com", "ns1.example.com.", 3600)
            .is_ok());
        assert!(pdns
            .render_zone_config(&zone, &records)
            .contains("\"example.com\""));
    }
}
