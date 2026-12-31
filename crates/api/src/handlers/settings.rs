//! Settings catalogue endpoints: the write-time reference (catalog), the stored
//! rows, the resolved cascade, and validated writes. Every write logs an
//! `events` row (category `settings`, old and new value, human actor).
//!
//! Validation order on PUT (docs/design-settings-catalogue.md section 6): key
//! exists, target shape, level allowed, value shape, reference exists, target
//! exists, model rules (P1: a `*.model` requires its `*.key` at the same level
//! and must belong to the provider carried by that referenced row), then the
//! upsert and its event in one transaction. DELETE of a seeded workspace-level
//! row resets it to the catalogue default in the same transaction (P2
//! validated). Model keys are cataloged but not plugged as consumers yet.

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Extension, Json,
};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::Value;
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;
use validator::Validate;

use shared::{
    cascade::{resolve_key, resolve_model, Chain},
    error::{AppError, AppResult, ErrorCode},
    settings::{
        DefaultValue, PutSetting, ReferenceKind, ResolvedEntry, ResolvedSettings,
        SettingCatalogEntry, SettingEntry, SettingKey, SettingLevel, SettingRow, SettingTarget,
        CATALOG,
    },
};

use crate::middleware::auth::{resolve_tenant, AuthAccount};
use crate::models::Gateway;
use crate::routes::AppState;

/// One row of the `settings` table as the database returns it.
#[derive(Debug, Clone)]
struct DbSettingRow {
    key: String,
    value: Value,
    channel_id: Option<Uuid>,
    agent_id: Option<Uuid>,
    workflow_id: Option<Uuid>,
    step_key: Option<String>,
    updated_at: DateTime<Utc>,
}

impl DbSettingRow {
    fn to_row(&self) -> SettingRow {
        SettingRow {
            key: self.key.clone(),
            value: self.value.clone(),
            channel_id: self.channel_id,
            agent_id: self.agent_id,
            workflow_id: self.workflow_id,
            step_key: self.step_key.clone(),
        }
    }

    fn to_entry(&self) -> SettingEntry {
        SettingEntry {
            key: self.key.clone(),
            value: self.value.clone(),
            channel_id: self.channel_id,
            agent_id: self.agent_id,
            workflow_id: self.workflow_id,
            step_key: self.step_key.clone(),
            updated_at: self.updated_at,
            orphaned: SettingKey::from_name(&self.key).is_none(),
        }
    }
}

/// All rows of the tenant, ordered by key. Resolution filters them in Rust:
/// one query, and the chain matching is pure and unit-tested.
async fn fetch_rows(pool: &PgPool, tenant_id: Uuid) -> AppResult<Vec<DbSettingRow>> {
    sqlx::query_as!(
        DbSettingRow,
        r#"SELECT key, value, channel_id, agent_id, workflow_id, step_key, updated_at
           FROM settings WHERE tenant_id = $1 ORDER BY key"#,
        tenant_id
    )
    .fetch_all(pool)
    .await
    .map_err(AppError::Database)
}

/// The row of `key` at exactly the target's level columns. `IS NOT DISTINCT
/// FROM` is NULL-safe equality, so one query serves every level.
async fn fetch_level_row(
    pool: &PgPool,
    tenant_id: Uuid,
    key: &str,
    target: &SettingTarget,
) -> AppResult<Option<DbSettingRow>> {
    sqlx::query_as!(
        DbSettingRow,
        r#"SELECT key, value, channel_id, agent_id, workflow_id, step_key, updated_at
           FROM settings
           WHERE tenant_id = $1 AND key = $2
             AND channel_id IS NOT DISTINCT FROM $3
             AND agent_id IS NOT DISTINCT FROM $4
             AND workflow_id IS NOT DISTINCT FROM $5
             AND step_key IS NOT DISTINCT FROM $6"#,
        tenant_id,
        key,
        target.channel_id,
        target.agent_id,
        target.workflow_id,
        target.step_key
    )
    .fetch_optional(pool)
    .await
    .map_err(AppError::Database)
}

/// The payload of a settings change event.
struct ChangeEvent<'a> {
    /// The wire name of the key.
    key: &'a str,
    /// `changed` or `removed` (a reset logs `changed`, the default as new value).
    event_type: &'a str,
    /// The value before the write, when a row existed.
    old_value: Option<&'a Value>,
    /// The value after the write, `None` for a removal.
    new_value: Option<&'a Value>,
}

/// Inserts the `events` row of a settings write (category `settings`). The
/// value of a `*.key` setting is a UUID reference, never a secret.
async fn log_event(
    conn: &mut sqlx::PgConnection,
    tenant_id: Uuid,
    actor_account_id: Uuid,
    target: &SettingTarget,
    event: &ChangeEvent<'_>,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO events (tenant_id, channel_id, actor_account_id, category, type, data)
           VALUES ($1, $2, $3, 'settings', $4, $5)"#,
        tenant_id,
        target.channel_id,
        actor_account_id,
        event.event_type,
        serde_json::json!({
            "key": event.key,
            "level": {
                "channel_id": target.channel_id,
                "agent_id": target.agent_id,
                "workflow_id": target.workflow_id,
                "step_key": target.step_key,
            },
            "old_value": event.old_value,
            "new_value": event.new_value,
        })
    )
    .execute(conn)
    .await
    .map_err(AppError::Database)?;
    Ok(())
}

/// Upserts the row at the target level and logs the change, in the caller's
/// transaction. Returns the stored row.
pub(crate) async fn write_setting(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: Uuid,
    actor_account_id: Uuid,
    key: SettingKey,
    target: &SettingTarget,
    value: Value,
) -> AppResult<SettingEntry> {
    let existing = sqlx::query_as!(
        DbSettingRow,
        r#"SELECT key, value, channel_id, agent_id, workflow_id, step_key, updated_at
           FROM settings
           WHERE tenant_id = $1 AND key = $2
             AND channel_id IS NOT DISTINCT FROM $3
             AND agent_id IS NOT DISTINCT FROM $4
             AND workflow_id IS NOT DISTINCT FROM $5
             AND step_key IS NOT DISTINCT FROM $6"#,
        tenant_id,
        key.as_str(),
        target.channel_id,
        target.agent_id,
        target.workflow_id,
        target.step_key
    )
    .fetch_optional(&mut **tx)
    .await
    .map_err(AppError::Database)?;
    let row = sqlx::query_as!(
        DbSettingRow,
        r#"INSERT INTO settings (tenant_id, channel_id, agent_id, workflow_id, step_key, key, value)
           VALUES ($1, $2, $3, $4, $5, $6, $7)
           ON CONFLICT (tenant_id, channel_id, agent_id, workflow_id, step_key, key)
           DO UPDATE SET value = EXCLUDED.value, updated_at = now()
           RETURNING key, value, channel_id, agent_id, workflow_id, step_key, updated_at"#,
        tenant_id,
        target.channel_id,
        target.agent_id,
        target.workflow_id,
        target.step_key,
        key.as_str(),
        value
    )
    .fetch_one(&mut **tx)
    .await
    .map_err(AppError::Database)?;
    log_event(
        tx,
        tenant_id,
        actor_account_id,
        target,
        &ChangeEvent {
            key: key.as_str(),
            event_type: "changed",
            old_value: existing.as_ref().map(|row| &row.value),
            new_value: Some(&row.value),
        },
    )
    .await?;
    Ok(row.to_entry())
}

/// Removes the row at the target level and logs the removal. P2 validated:
/// deleting the seeded workspace-level row of a key that has a default resets
/// it to the catalogue default in the same transaction instead of removing it.
/// Returns true when the row was reset, false when it was removed.
pub(crate) async fn remove_setting(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: Uuid,
    actor_account_id: Uuid,
    key_name: &str,
    key: Option<SettingKey>,
    target: &SettingTarget,
) -> AppResult<bool> {
    let existing = sqlx::query_as!(
        DbSettingRow,
        r#"SELECT key, value, channel_id, agent_id, workflow_id, step_key, updated_at
           FROM settings
           WHERE tenant_id = $1 AND key = $2
             AND channel_id IS NOT DISTINCT FROM $3
             AND agent_id IS NOT DISTINCT FROM $4
             AND workflow_id IS NOT DISTINCT FROM $5
             AND step_key IS NOT DISTINCT FROM $6"#,
        tenant_id,
        key_name,
        target.channel_id,
        target.agent_id,
        target.workflow_id,
        target.step_key
    )
    .fetch_optional(&mut **tx)
    .await
    .map_err(AppError::Database)?;
    let Some(existing) = existing else {
        return Err(AppError::coded(
            ErrorCode::SettingNotFound,
            404,
            format!("setting \"{key_name}\" not found at this level"),
        ));
    };
    let seeded_default = key
        .and_then(|setting_key| setting_key.spec().default)
        .filter(|_| target.is_workspace());
    if let Some(default) = seeded_default {
        let new_value = default.to_json();
        sqlx::query!(
            r#"UPDATE settings SET value = $3, updated_at = now()
               WHERE tenant_id = $1 AND key = $2
                 AND channel_id IS NOT DISTINCT FROM $4
                 AND agent_id IS NOT DISTINCT FROM $5
                 AND workflow_id IS NOT DISTINCT FROM $6
                 AND step_key IS NOT DISTINCT FROM $7"#,
            tenant_id,
            key_name,
            new_value,
            target.channel_id,
            target.agent_id,
            target.workflow_id,
            target.step_key
        )
        .execute(&mut **tx)
        .await
        .map_err(AppError::Database)?;
        log_event(
            tx,
            tenant_id,
            actor_account_id,
            target,
            &ChangeEvent {
                key: key_name,
                event_type: "changed",
                old_value: Some(&existing.value),
                new_value: Some(&new_value),
            },
        )
        .await?;
        return Ok(true);
    }
    sqlx::query!(
        r#"DELETE FROM settings
           WHERE tenant_id = $1 AND key = $2
             AND channel_id IS NOT DISTINCT FROM $3
             AND agent_id IS NOT DISTINCT FROM $4
             AND workflow_id IS NOT DISTINCT FROM $5
             AND step_key IS NOT DISTINCT FROM $6"#,
        tenant_id,
        key_name,
        target.channel_id,
        target.agent_id,
        target.workflow_id,
        target.step_key
    )
    .execute(&mut **tx)
    .await
    .map_err(AppError::Database)?;
    log_event(
        tx,
        tenant_id,
        actor_account_id,
        target,
        &ChangeEvent {
            key: key_name,
            event_type: "removed",
            old_value: Some(&existing.value),
            new_value: None,
        },
    )
    .await?;
    Ok(false)
}

/// Parses a `*.key` value and checks the referenced `secrets` row exists in
/// this tenant (P1: a reference, never the secret).
pub(crate) async fn ensure_secret_reference(
    pool: &PgPool,
    tenant_id: Uuid,
    setting_key: SettingKey,
    value: &Value,
) -> AppResult<Uuid> {
    let key_id = value
        .as_str()
        .and_then(|raw| Uuid::parse_str(raw).ok())
        .ok_or_else(|| {
            AppError::coded(
                ErrorCode::SettingInvalidValue,
                422,
                format!("{} must be the UUID of a secrets row", setting_key.as_str()),
            )
        })?;
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS(SELECT 1 FROM secrets WHERE tenant_id = $1 AND id = $2)"#,
        tenant_id,
        key_id
    )
    .fetch_one(pool)
    .await
    .map_err(AppError::Database)?;
    if !exists.unwrap_or(false) {
        return Err(AppError::coded(
            ErrorCode::SettingTargetNotFound,
            422,
            format!("secret key {key_id} not found in this workspace"),
        ));
    }
    Ok(key_id)
}

/// Checks the write target exists in this tenant. Workflow targets open with
/// the workflows block (no table yet).
pub(crate) async fn ensure_target_exists(
    pool: &PgPool,
    tenant_id: Uuid,
    target: &SettingTarget,
) -> AppResult<()> {
    if let Some(channel_id) = target.channel_id {
        let exists = sqlx::query_scalar!(
            r#"SELECT EXISTS(SELECT 1 FROM channels WHERE tenant_id = $1 AND id = $2 AND archived_at IS NULL)"#,
            tenant_id,
            channel_id
        )
        .fetch_one(pool)
        .await
        .map_err(AppError::Database)?;
        if !exists.unwrap_or(false) {
            return Err(AppError::coded(
                ErrorCode::SettingTargetNotFound,
                422,
                format!("channel {channel_id} not found in this workspace"),
            ));
        }
    }
    if let Some(agent_id) = target.agent_id {
        let exists = sqlx::query_scalar!(
            r#"SELECT EXISTS(SELECT 1 FROM agents WHERE tenant_id = $1 AND id = $2 AND archived_at IS NULL)"#,
            tenant_id,
            agent_id
        )
        .fetch_one(pool)
        .await
        .map_err(AppError::Database)?;
        if !exists.unwrap_or(false) {
            return Err(AppError::coded(
                ErrorCode::SettingTargetNotFound,
                422,
                format!("agent {agent_id} not found in this workspace"),
            ));
        }
    }
    if target.workflow_id.is_some() {
        return Err(AppError::coded(
            ErrorCode::SettingTargetNotFound,
            422,
            "workflow targets open with the workflows block",
        ));
    }
    Ok(())
}

/// Model rules (P1): a `*.model` requires its `*.key` at the same level, and
/// the model id must belong to the provider carried by that referenced row.
/// No-op for keys that are not model keys of this level.
pub(crate) async fn ensure_model_pair(
    pool: &PgPool,
    gateway: &Gateway,
    tenant_id: Uuid,
    setting_key: SettingKey,
    level: SettingLevel,
    target: &SettingTarget,
    model: &str,
) -> AppResult<()> {
    if level.model_key() != Some(setting_key) && level.model_fallback_key() != Some(setting_key) {
        return Ok(());
    }
    let Some(companion) = level.key_reference() else {
        return Ok(());
    };
    let Some(companion_row) = fetch_level_row(pool, tenant_id, companion.as_str(), target).await?
    else {
        return Err(AppError::coded(
            ErrorCode::SettingInvalidValue,
            422,
            format!(
                "{} requires {} at the same level",
                setting_key.as_str(),
                companion.as_str()
            ),
        ));
    };
    let key_id = companion_row
        .value
        .as_str()
        .and_then(|raw| Uuid::parse_str(raw).ok())
        .ok_or_else(|| {
            AppError::coded(
                ErrorCode::SettingInvalidValue,
                422,
                format!("{} does not hold a UUID reference", companion.as_str()),
            )
        })?;
    let provider = sqlx::query_scalar!(
        r#"SELECT provider FROM secrets WHERE tenant_id = $1 AND id = $2"#,
        tenant_id,
        key_id
    )
    .fetch_optional(pool)
    .await
    .map_err(AppError::Database)?
    .ok_or_else(|| {
        AppError::coded(
            ErrorCode::SettingTargetNotFound,
            422,
            format!("secret key {key_id} not found in this workspace"),
        )
    })?;
    let provider_info = gateway.provider(&provider)?;
    if !provider_info.models().contains(&model) {
        return Err(AppError::coded(
            ErrorCode::SettingInvalidValue,
            422,
            format!("model \"{model}\" is not in the catalog of provider \"{provider}\""),
        ));
    }
    Ok(())
}

/// Seeds one workspace-level row per catalogue key that has a default
/// (Decision 2), in the caller's transaction (workspace creation).
pub(crate) async fn seed_workspace_defaults(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: Uuid,
) -> AppResult<()> {
    for spec in CATALOG {
        let Some(default) = spec.default else {
            continue;
        };
        sqlx::query!(
            r#"INSERT INTO settings (tenant_id, key, value) VALUES ($1, $2, $3)
               ON CONFLICT DO NOTHING"#,
            tenant_id,
            spec.key.as_str(),
            default.to_json()
        )
        .execute(&mut **tx)
        .await
        .map_err(AppError::Database)?;
    }
    Ok(())
}

/// `GET /settings/catalog`: the write-time reference. Never consulted at
/// resolution time (Decision 2).
#[utoipa::path(get, path = "/api/v1/settings/catalog", tag = "settings", responses((status = 200, description = "The settings catalogue (write-time reference)", body = [shared::settings::SettingCatalogEntry]), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse)))]
pub async fn list_catalog() -> Json<Vec<SettingCatalogEntry>> {
    Json(
        CATALOG
            .iter()
            .map(|spec| SettingCatalogEntry {
                key: spec.key.as_str().to_string(),
                description: spec.description.to_string(),
                levels: spec.levels.to_vec(),
                default: spec.default.map(DefaultValue::to_json),
                references: spec.references,
            })
            .collect(),
    )
}

/// Whether a row sits exactly at the target's level columns. An all-empty
/// target lists every row of the workspace.
fn matches_target(row: &DbSettingRow, target: &SettingTarget) -> bool {
    if target.is_workspace() {
        return true;
    }
    row.channel_id == target.channel_id
        && row.agent_id == target.agent_id
        && row.workflow_id == target.workflow_id
        && row.step_key == target.step_key
}

/// `GET /settings`: the stored rows, optionally narrowed to one level.
#[utoipa::path(get, path = "/api/v1/settings", tag = "settings", params(("channel_id" = Option<uuid::Uuid>, Query, description = "Narrow to this channel or category level"), ("agent_id" = Option<uuid::Uuid>, Query, description = "Narrow to this agent level"), ("workflow_id" = Option<uuid::Uuid>, Query, description = "Narrow to this workflow level"), ("step_key" = Option<String>, Query, description = "Narrow to this step level")), responses((status = 200, description = "Stored settings rows (orphaned keys flagged)", body = [shared::settings::SettingEntry]), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse), (status = 422, description = "Invalid level target", body = shared::error::ErrorResponse)))]
pub async fn list_settings(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Query(target): Query<SettingTarget>,
) -> AppResult<Json<Vec<SettingEntry>>> {
    target
        .validate_shape()
        .map_err(|detail| AppError::coded(ErrorCode::SettingInvalidLevel, 422, detail))?;
    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;
    let rows = fetch_rows(&state.pool, tenant_id).await?;
    let entries = rows
        .iter()
        .filter(|row| matches_target(row, &target))
        .map(DbSettingRow::to_entry)
        .collect();
    Ok(Json(entries))
}

/// Query of `GET /settings/resolved`: the chain to resolve. Every rung is
/// optional — resolution runs over the rungs provided, plus the workspace rung
/// always as last resort. `agent_id` is the executing agent (P1: dynamic
/// inheritance); without it the model family resolves `Unset`.
#[derive(Debug, Deserialize)]
pub struct ResolvedQuery {
    category_id: Option<Uuid>,
    channel_id: Option<Uuid>,
    agent_id: Option<Uuid>,
    workflow_id: Option<Uuid>,
    step_key: Option<String>,
}

/// `GET /settings/resolved`: the effective value of every catalogue key for a
/// chain, from the rows only, plus the model family resolved as a pair. An
/// empty query resolves at workspace level.
#[utoipa::path(get, path = "/api/v1/settings/resolved", tag = "settings", params(("category_id" = Option<uuid::Uuid>, Query, description = "The category of the origin channel"), ("channel_id" = Option<uuid::Uuid>, Query, description = "The origin channel"), ("agent_id" = Option<uuid::Uuid>, Query, description = "The executing agent"), ("workflow_id" = Option<uuid::Uuid>, Query, description = "The workflow being executed"), ("step_key" = Option<String>, Query, description = "The step being executed")), responses((status = 200, description = "Resolved settings for the chain", body = shared::settings::ResolvedSettings), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse)))]
pub async fn get_resolved(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Query(query): Query<ResolvedQuery>,
) -> AppResult<Json<ResolvedSettings>> {
    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;
    let chain = Chain {
        category_id: query.category_id,
        channel_id: query.channel_id,
        agent_id: query.agent_id,
        workflow_id: query.workflow_id,
        step_key: query.step_key,
    };
    let rows = fetch_rows(&state.pool, tenant_id).await?;
    let setting_rows: Vec<SettingRow> = rows.iter().map(DbSettingRow::to_row).collect();
    let entries = CATALOG
        .iter()
        .map(|spec| {
            let resolved = resolve_key(&setting_rows, &chain, spec.key);
            ResolvedEntry {
                key: spec.key.as_str().to_string(),
                value: resolved.value,
                origin: resolved.origin,
            }
        })
        .collect();
    let model = resolve_model(&setting_rows, &chain);
    Ok(Json(ResolvedSettings { entries, model }))
}

/// `PUT /settings/{key}`: upsert at one level, validated against the catalogue.
#[utoipa::path(put, path = "/api/v1/settings/{key}", tag = "settings", params(("key" = String, Path, description = "Wire name of the setting key, e.g. limits.tool_output_chars")), request_body = shared::settings::PutSetting, responses((status = 200, description = "The stored row", body = shared::settings::SettingEntry), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse), (status = 422, description = "Validation error", body = shared::error::ErrorResponse)))]
pub async fn put_setting(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Path(key): Path<String>,
    Json(payload): Json<PutSetting>,
) -> AppResult<Json<SettingEntry>> {
    payload.validate().map_err(|e| AppError::validation(&e))?;
    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;
    let target = payload.target();

    let Some(setting_key) = SettingKey::from_name(&key) else {
        return Err(AppError::coded(
            ErrorCode::SettingUnknownKey,
            422,
            format!("unknown setting key \"{key}\""),
        ));
    };
    let spec = setting_key.spec();
    target
        .validate_shape()
        .map_err(|detail| AppError::coded(ErrorCode::SettingInvalidLevel, 422, detail))?;
    let level = target.level();
    if !spec.levels.contains(&level) {
        return Err(AppError::coded(
            ErrorCode::SettingInvalidLevel,
            422,
            format!(
                "{} cannot be set at the {} level",
                setting_key.as_str(),
                level.as_str()
            ),
        ));
    }
    setting_key
        .validate_value(&payload.value)
        .map_err(|detail| AppError::coded(ErrorCode::SettingInvalidValue, 422, detail))?;

    if spec.references == Some(ReferenceKind::SecretRow) {
        ensure_secret_reference(&state.pool, tenant_id, setting_key, &payload.value).await?;
    }
    ensure_target_exists(&state.pool, tenant_id, &target).await?;
    if let Some(model) = payload.value.as_str() {
        ensure_model_pair(
            &state.pool,
            &state.gateway,
            tenant_id,
            setting_key,
            level,
            &target,
            model,
        )
        .await?;
    }

    let mut tx = state.pool.begin().await.map_err(AppError::Database)?;
    let entry = write_setting(
        &mut tx,
        tenant_id,
        auth.0,
        setting_key,
        &target,
        payload.value,
    )
    .await?;
    tx.commit().await.map_err(AppError::Database)?;
    Ok(Json(entry))
}

/// `DELETE /settings/{key}`: remove the row at one level. Unknown keys are
/// still accepted (orphan cleanup). A seeded workspace-level row of a key with
/// a default is reset to that default instead (P2 validated).
#[utoipa::path(delete, path = "/api/v1/settings/{key}", tag = "settings", params(("key" = String, Path, description = "Wire name of the setting key"), ("channel_id" = Option<uuid::Uuid>, Query, description = "The channel or category level"), ("agent_id" = Option<uuid::Uuid>, Query, description = "The agent level"), ("workflow_id" = Option<uuid::Uuid>, Query, description = "The workflow level"), ("step_key" = Option<String>, Query, description = "The step level")), responses((status = 204, description = "Removed, or reset to the seeded default"), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse), (status = 404, description = "No row at this level", body = shared::error::ErrorResponse), (status = 422, description = "Invalid level target", body = shared::error::ErrorResponse)))]
pub async fn delete_setting(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Path(key): Path<String>,
    Query(target): Query<SettingTarget>,
) -> AppResult<StatusCode> {
    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;
    target
        .validate_shape()
        .map_err(|detail| AppError::coded(ErrorCode::SettingInvalidLevel, 422, detail))?;
    let setting_key = SettingKey::from_name(&key);
    let mut tx = state.pool.begin().await.map_err(AppError::Database)?;
    remove_setting(&mut tx, tenant_id, auth.0, &key, setting_key, &target).await?;
    tx.commit().await.map_err(AppError::Database)?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db_row(key: &str, channel_id: Option<Uuid>, agent_id: Option<Uuid>) -> DbSettingRow {
        DbSettingRow {
            key: key.to_string(),
            value: Value::from(1),
            channel_id,
            agent_id,
            workflow_id: None,
            step_key: None,
            updated_at: Utc::now(),
        }
    }

    #[test]
    fn matches_target_filters_the_exact_level() {
        let channel = Uuid::new_v4();
        let agent = Uuid::new_v4();
        let workspace_row = db_row("limits.tool_output_chars", None, None);
        let channel_row = db_row("limits.tool_output_chars", Some(channel), None);
        let agent_row = db_row("limits.tool_output_chars", None, Some(agent));
        let all = SettingTarget::default();
        assert!(matches_target(&workspace_row, &all));
        assert!(matches_target(&channel_row, &all));
        let channel_target = SettingTarget {
            channel_id: Some(channel),
            agent_id: None,
            workflow_id: None,
            step_key: None,
        };
        assert!(!matches_target(&workspace_row, &channel_target));
        assert!(matches_target(&channel_row, &channel_target));
        assert!(!matches_target(&agent_row, &channel_target));
        let agent_target = SettingTarget {
            channel_id: None,
            agent_id: Some(agent),
            workflow_id: None,
            step_key: None,
        };
        assert!(matches_target(&agent_row, &agent_target));
        assert!(!matches_target(&workspace_row, &agent_target));
    }
}

#[cfg(test)]
mod db_tests {
    //! Integration tests against a real database, skipped unless
    //! `FACTORY_TEST_DATABASE_URL` is set (same pattern as sessions/tests.rs:
    //! CI runs nextest with no Postgres). Point it at a disposable database.

    use super::*;
    use sqlx::postgres::PgPoolOptions;
    use sqlx::Acquire;

    async fn test_pool() -> Option<PgPool> {
        let url = std::env::var("FACTORY_TEST_DATABASE_URL").ok()?;
        let pool = PgPoolOptions::new()
            .max_connections(2)
            .connect(&url)
            .await
            .ok()?;
        sqlx::migrate!("../../migrations").run(&pool).await.ok()?;
        Some(pool)
    }

    async fn new_workspace(pool: &PgPool, name: &str) -> Uuid {
        sqlx::query_scalar!(
            r#"INSERT INTO workspaces (name) VALUES ($1) RETURNING id"#,
            name
        )
        .fetch_one(pool)
        .await
        .expect("workspace insert")
    }

    async fn new_agent(pool: &PgPool, tenant_id: Uuid) -> Uuid {
        sqlx::query_scalar!(
            r#"INSERT INTO agents (tenant_id, name) VALUES ($1, 'test-agent') RETURNING id"#,
            tenant_id
        )
        .fetch_one(pool)
        .await
        .expect("agent insert")
    }

    async fn new_secret(pool: &PgPool, tenant_id: Uuid, name: &str) -> Uuid {
        sqlx::query_scalar!(
            r#"INSERT INTO secrets (tenant_id, name, ciphertext, provider)
               VALUES ($1, $2, '\x00', 'mistral') RETURNING id"#,
            tenant_id,
            name
        )
        .fetch_one(pool)
        .await
        .expect("secret insert")
    }

    /// A real account row: `events.actor_account_id` has a foreign key to it.
    async fn new_account(pool: &PgPool) -> Uuid {
        let id = Uuid::new_v4();
        let email = format!("test-{id}@example.com");
        let username = format!("u{}", &id.simple().to_string()[..12]);
        sqlx::query_scalar!(
            r#"INSERT INTO accounts (email, name, unique_username) VALUES ($1, $2, $3) RETURNING id"#,
            email,
            username,
            username
        )
        .fetch_one(pool)
        .await
        .expect("account insert")
    }

    #[tokio::test]
    async fn seeding_inserts_one_row_per_defaulted_key_and_is_idempotent() {
        let Some(pool) = test_pool().await else {
            return;
        };
        let tenant_id = new_workspace(&pool, "seed-test").await;
        for _ in 0..2 {
            let mut tx = pool.begin().await.expect("tx");
            seed_workspace_defaults(&mut tx, tenant_id)
                .await
                .expect("seed");
            tx.commit().await.expect("commit");
        }
        let rows = fetch_rows(&pool, tenant_id).await.expect("rows");
        assert_eq!(rows.len(), 2, "one row per defaulted key is seeded");
        let tool_output = rows
            .iter()
            .find(|row| row.key == "limits.tool_output_chars")
            .expect("the tool output cap row");
        assert_eq!(tool_output.value, Value::from(20_000));
        assert!(tool_output.channel_id.is_none() && tool_output.agent_id.is_none());
        let mentions = rows
            .iter()
            .find(|row| row.key == "limits.max_agent_mentions")
            .expect("the mention cap row");
        assert_eq!(mentions.value, Value::from(3));
        assert!(mentions.channel_id.is_none() && mentions.agent_id.is_none());
    }

    #[tokio::test]
    async fn write_setting_upserts_in_place_and_logs_events() {
        let Some(pool) = test_pool().await else {
            return;
        };
        let tenant_id = new_workspace(&pool, "write-test").await;
        let actor = new_account(&pool).await;
        let target = SettingTarget::default();
        let key = SettingKey::LimitsToolOutputChars;
        let mut tx = pool.begin().await.expect("tx");
        let entry = write_setting(&mut tx, tenant_id, actor, key, &target, Value::from(5_000))
            .await
            .expect("write");
        tx.commit().await.expect("commit");
        assert_eq!(entry.value, Value::from(5_000));
        assert!(!entry.orphaned);

        let mut tx = pool.begin().await.expect("tx");
        write_setting(&mut tx, tenant_id, actor, key, &target, Value::from(7_000))
            .await
            .expect("second write");
        tx.commit().await.expect("commit");
        let rows = fetch_rows(&pool, tenant_id).await.expect("rows");
        let stored = rows
            .iter()
            .filter(|row| row.key == "limits.tool_output_chars")
            .collect::<Vec<_>>();
        assert_eq!(stored.len(), 1, "the upsert updates in place");
        assert_eq!(stored[0].value, Value::from(7_000));

        let events: i64 = sqlx::query_scalar!(
            r#"SELECT count(*) FROM events WHERE tenant_id = $1 AND category = 'settings'"#,
            tenant_id
        )
        .fetch_one(&pool)
        .await
        .expect("event count")
        .unwrap_or(0);
        assert_eq!(events, 2, "one event per write");
    }

    #[tokio::test]
    async fn remove_setting_resets_seeded_row_and_removes_overrides() {
        let Some(pool) = test_pool().await else {
            return;
        };
        let tenant_id = new_workspace(&pool, "remove-test").await;
        let actor = new_account(&pool).await;
        let target = SettingTarget::default();
        let mut tx = pool.begin().await.expect("tx");
        seed_workspace_defaults(&mut tx, tenant_id)
            .await
            .expect("seed");
        tx.commit().await.expect("commit");
        let mut tx = pool.begin().await.expect("tx");
        write_setting(
            &mut tx,
            tenant_id,
            actor,
            SettingKey::LimitsToolOutputChars,
            &target,
            Value::from(5_000),
        )
        .await
        .expect("override");
        tx.commit().await.expect("commit");

        let mut tx = pool.begin().await.expect("tx");
        let reset = remove_setting(
            &mut tx,
            tenant_id,
            actor,
            "limits.tool_output_chars",
            Some(SettingKey::LimitsToolOutputChars),
            &target,
        )
        .await
        .expect("remove");
        tx.commit().await.expect("commit");
        assert!(
            reset,
            "the seeded workspace row resets instead of being removed"
        );
        let rows = fetch_rows(&pool, tenant_id).await.expect("rows");
        let tool_output = rows
            .iter()
            .filter(|row| row.key == "limits.tool_output_chars")
            .collect::<Vec<_>>();
        assert_eq!(tool_output.len(), 1);
        assert_eq!(
            tool_output[0].value,
            Value::from(20_000),
            "reset to the catalogue default"
        );

        let agent_id = new_agent(&pool, tenant_id).await;
        let agent_target = SettingTarget {
            channel_id: None,
            agent_id: Some(agent_id),
            workflow_id: None,
            step_key: None,
        };
        let mut tx = pool.begin().await.expect("tx");
        write_setting(
            &mut tx,
            tenant_id,
            actor,
            SettingKey::LimitsToolOutputChars,
            &agent_target,
            Value::from(3_000),
        )
        .await
        .expect("agent write");
        tx.commit().await.expect("commit");
        let mut tx = pool.begin().await.expect("tx");
        let reset = remove_setting(
            &mut tx,
            tenant_id,
            actor,
            "limits.tool_output_chars",
            Some(SettingKey::LimitsToolOutputChars),
            &agent_target,
        )
        .await
        .expect("remove agent row");
        tx.commit().await.expect("commit");
        assert!(!reset, "an agent-level override is removed, not reset");
        let rows = fetch_rows(&pool, tenant_id).await.expect("rows");
        let tool_output = rows
            .iter()
            .filter(|row| row.key == "limits.tool_output_chars")
            .collect::<Vec<_>>();
        assert_eq!(
            tool_output.len(),
            1,
            "only the workspace row of the key remains"
        );
        assert!(tool_output[0].agent_id.is_none());
    }

    #[tokio::test]
    async fn remove_setting_absent_row_is_not_found() {
        let Some(pool) = test_pool().await else {
            return;
        };
        let tenant_id = new_workspace(&pool, "absent-test").await;
        let mut tx = pool.begin().await.expect("tx");
        let err = remove_setting(
            &mut tx,
            tenant_id,
            Uuid::new_v4(),
            "limits.tool_output_chars",
            Some(SettingKey::LimitsToolOutputChars),
            &SettingTarget::default(),
        )
        .await
        .expect_err("absent row");
        tx.rollback().await.expect("rollback");
        assert_eq!(err.code(), "setting.not_found");
    }

    #[tokio::test]
    async fn table_constraints_refuse_invalid_rows() {
        let Some(pool) = test_pool().await else {
            return;
        };
        let tenant_id = new_workspace(&pool, "constraint-test").await;
        let other_tenant = new_workspace(&pool, "constraint-other").await;
        let agent_id = new_agent(&pool, tenant_id).await;
        let category = sqlx::query_scalar!(
            r#"INSERT INTO channels (tenant_id, kind, name) VALUES ($1, 'category', 'Cat') RETURNING id"#,
            other_tenant
        )
        .fetch_one(&pool)
        .await
        .expect("category");
        let channel_id = sqlx::query_scalar!(
            r#"INSERT INTO channels (tenant_id, kind, parent_id, name) VALUES ($1, 'channel', $2, 'general') RETURNING id"#,
            other_tenant,
            category
        )
        .fetch_one(&pool)
        .await
        .expect("channel");

        let err = sqlx::query!(
            r#"INSERT INTO settings (tenant_id, channel_id, agent_id, key, value)
               VALUES ($1, $2, $3, 'limits.tool_output_chars', '1')"#,
            tenant_id,
            channel_id,
            agent_id
        )
        .execute(&pool)
        .await
        .expect_err("channel xor agent");
        assert!(matches!(err, sqlx::Error::Database(_)), "CHECK refused");

        let err = sqlx::query!(
            r#"INSERT INTO settings (tenant_id, channel_id, key, value)
               VALUES ($1, $2, 'limits.tool_output_chars', '1')"#,
            tenant_id,
            channel_id
        )
        .execute(&pool)
        .await
        .expect_err("cross-tenant channel");
        assert!(
            matches!(err, sqlx::Error::Database(_)),
            "composite FK refused"
        );

        sqlx::query!(
            r#"INSERT INTO settings (tenant_id, key, value) VALUES ($1, 'limits.tool_output_chars', '1')"#,
            tenant_id
        )
        .execute(&pool)
        .await
        .expect("first row");
        let err = sqlx::query!(
            r#"INSERT INTO settings (tenant_id, key, value) VALUES ($1, 'limits.tool_output_chars', '2')"#,
            tenant_id
        )
        .execute(&pool)
        .await
        .expect_err("duplicate row");
        assert!(
            matches!(err, sqlx::Error::Database(_)),
            "unique index refused"
        );
    }

    #[tokio::test]
    async fn secret_reference_validation_checks_existence_and_tenant() {
        let Some(pool) = test_pool().await else {
            return;
        };
        let tenant_id = new_workspace(&pool, "ref-test").await;
        let other_tenant = new_workspace(&pool, "ref-other").await;
        let own_secret = new_secret(&pool, tenant_id, "own-key").await;
        let other_secret = new_secret(&pool, other_tenant, "other-key").await;
        let key = SettingKey::AgentKey;

        let id =
            ensure_secret_reference(&pool, tenant_id, key, &Value::from(own_secret.to_string()))
                .await
                .expect("own secret");
        assert_eq!(id, own_secret);

        let err = ensure_secret_reference(
            &pool,
            tenant_id,
            key,
            &Value::from(Uuid::new_v4().to_string()),
        )
        .await
        .expect_err("unknown secret");
        assert_eq!(err.code(), "setting.target_not_found");

        let err = ensure_secret_reference(
            &pool,
            tenant_id,
            key,
            &Value::from(other_secret.to_string()),
        )
        .await
        .expect_err("cross-tenant secret");
        assert_eq!(err.code(), "setting.target_not_found");

        let err = ensure_secret_reference(&pool, tenant_id, key, &Value::from("nope"))
            .await
            .expect_err("not a uuid");
        assert_eq!(err.code(), "setting.invalid_value");
    }

    #[tokio::test]
    async fn model_rules_require_key_at_same_level_and_provider_consistency() {
        let Some(pool) = test_pool().await else {
            return;
        };
        let tenant_id = new_workspace(&pool, "model-test").await;
        let actor = new_account(&pool).await;
        let agent_id = new_agent(&pool, tenant_id).await;
        let secret_id = new_secret(&pool, tenant_id, "model-key").await;
        let gateway = Gateway::new();
        let target = SettingTarget {
            channel_id: None,
            agent_id: Some(agent_id),
            workflow_id: None,
            step_key: None,
        };

        let err = ensure_model_pair(
            &pool,
            &gateway,
            tenant_id,
            SettingKey::AgentModel,
            SettingLevel::Agent,
            &target,
            "mistral-large-latest",
        )
        .await
        .expect_err("missing key row");
        assert_eq!(err.code(), "setting.invalid_value");

        let mut tx = pool.begin().await.expect("tx");
        write_setting(
            &mut tx,
            tenant_id,
            actor,
            SettingKey::AgentKey,
            &target,
            Value::from(secret_id.to_string()),
        )
        .await
        .expect("key row");
        tx.commit().await.expect("commit");

        ensure_model_pair(
            &pool,
            &gateway,
            tenant_id,
            SettingKey::AgentModel,
            SettingLevel::Agent,
            &target,
            "mistral-large-latest",
        )
        .await
        .expect("model of the referenced provider");

        let err = ensure_model_pair(
            &pool,
            &gateway,
            tenant_id,
            SettingKey::AgentModel,
            SettingLevel::Agent,
            &target,
            "gpt-9000",
        )
        .await
        .expect_err("model outside the provider catalog");
        assert_eq!(err.code(), "setting.invalid_value");

        ensure_model_pair(
            &pool,
            &gateway,
            tenant_id,
            SettingKey::LimitsToolOutputChars,
            SettingLevel::Agent,
            &target,
            "whatever",
        )
        .await
        .expect("non-model keys are a no-op");
    }

    #[tokio::test]
    async fn target_existence_checks_channel_agent_and_workflow() {
        let Some(pool) = test_pool().await else {
            return;
        };
        let tenant_id = new_workspace(&pool, "target-test").await;
        let agent_id = new_agent(&pool, tenant_id).await;
        let ok_target = SettingTarget {
            channel_id: None,
            agent_id: Some(agent_id),
            workflow_id: None,
            step_key: None,
        };
        ensure_target_exists(&pool, tenant_id, &ok_target)
            .await
            .expect("existing agent");

        let missing = SettingTarget {
            channel_id: None,
            agent_id: Some(Uuid::new_v4()),
            workflow_id: None,
            step_key: None,
        };
        let err = ensure_target_exists(&pool, tenant_id, &missing)
            .await
            .expect_err("missing agent");
        assert_eq!(err.code(), "setting.target_not_found");

        let workflow_target = SettingTarget {
            channel_id: None,
            agent_id: Some(agent_id),
            workflow_id: Some(Uuid::new_v4()),
            step_key: None,
        };
        let err = ensure_target_exists(&pool, tenant_id, &workflow_target)
            .await
            .expect_err("workflow target");
        assert_eq!(err.code(), "setting.target_not_found");
    }

    /// Runs the migration file verbatim, but scoped to this test's own workspaces:
    /// the backfill sweeps every workspace, and on the database shared with the
    /// other tests running in parallel that global sweep writes into their
    /// workspaces and races their seeding on the settings unique index. A temp
    /// table shadows `workspaces` on this connection only (`pg_temp` is searched
    /// before `public`), so the unmodified migration sees only this test's rows —
    /// the same rule as the boot tests: a test scopes the sweep to its own
    /// workspace. The inserts land in the real `settings` table, for this test's
    /// workspaces only.
    #[tokio::test]
    async fn migration_1019_backfills_the_mention_cap_idempotently() {
        let Some(pool) = test_pool().await else {
            return;
        };
        let fresh = new_workspace(&pool, "backfill-fresh").await;
        let already = new_workspace(&pool, "backfill-already").await;
        sqlx::query!(
            r#"INSERT INTO settings (tenant_id, key, value)
               VALUES ($1, 'limits.max_agent_mentions', '7')"#,
            already
        )
        .execute(&pool)
        .await
        .expect("an existing row");

        let backfill = include_str!("../../../../migrations/1019_limits_max_agent_mentions.sql");
        let mut conn = pool.acquire().await.expect("a connection");
        let mut tx = conn.begin().await.expect("a transaction");
        sqlx::query(
            r"CREATE TEMP TABLE workspaces ON COMMIT DROP AS
               SELECT id FROM public.workspaces WHERE id = ANY($1::uuid[])",
        )
        .bind(vec![fresh, already])
        .execute(&mut *tx)
        .await
        .expect("the scoped workspaces");
        for _ in 0..2 {
            sqlx::raw_sql(backfill)
                .execute(&mut *tx)
                .await
                .expect("the backfill runs, twice");
        }
        tx.commit().await.expect("commit");

        let rows = fetch_rows(&pool, fresh).await.expect("rows");
        let seeded = rows
            .iter()
            .filter(|row| row.key == "limits.max_agent_mentions")
            .collect::<Vec<_>>();
        assert_eq!(seeded.len(), 1, "one workspace-level row is backfilled");
        assert_eq!(seeded[0].value, Value::from(3));
        assert!(seeded[0].channel_id.is_none() && seeded[0].agent_id.is_none());

        let rows = fetch_rows(&pool, already).await.expect("rows");
        let kept = rows
            .iter()
            .filter(|row| row.key == "limits.max_agent_mentions")
            .collect::<Vec<_>>();
        assert_eq!(kept.len(), 1, "the NOT EXISTS guard adds no second row");
        assert_eq!(
            kept[0].value,
            Value::from(7),
            "an existing value is never overwritten"
        );
    }
}
