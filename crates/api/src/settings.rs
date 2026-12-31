//! Consumer-side settings resolution. The API loads the rows of one key and
//! the pure cascade (`shared::cascade`) resolves them for a chain; consumers
//! (the session engine, the shared posting path) read a cap once per execution
//! or per posted message. The catalogue itself is never consulted at read time
//! (Decision 2: defaults are rows in the `settings` table).

use sqlx::PgConnection;
use uuid::Uuid;

use shared::error::{AppError, AppResult};
use shared::settings::{SettingKey, SettingRow};

/// The rows of one key for the tenant, as resolution reads them. Filtering by
/// key keeps the hot paths (every posted message) to the rows that matter; the
/// chain matching stays pure and unit-tested in `shared::cascade`.
pub(crate) async fn load_key_rows(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    key: SettingKey,
) -> AppResult<Vec<SettingRow>> {
    sqlx::query_as!(
        SettingRow,
        r#"SELECT key, value, channel_id, agent_id, workflow_id, step_key
           FROM settings WHERE tenant_id = $1 AND key = $2"#,
        tenant_id,
        key.as_str()
    )
    .fetch_all(conn)
    .await
    .map_err(AppError::Database)
}

/// The rows of the whole model family in one query, as `resolve_model` reads
/// them: every `*.model`, `*.key` and `*.model.fallback` key of the catalogue.
/// Loaded once per execution, not once per key.
pub(crate) async fn load_model_family_rows(
    conn: &mut PgConnection,
    tenant_id: Uuid,
) -> AppResult<Vec<SettingRow>> {
    let keys = SettingKey::ALL
        .iter()
        .filter(|key| key.is_model_family())
        .map(|key| key.as_str().to_owned())
        .collect::<Vec<_>>();
    sqlx::query_as!(
        SettingRow,
        r#"SELECT key, value, channel_id, agent_id, workflow_id, step_key
           FROM settings WHERE tenant_id = $1 AND key = ANY($2)"#,
        tenant_id,
        &keys
    )
    .fetch_all(conn)
    .await
    .map_err(AppError::Database)
}
