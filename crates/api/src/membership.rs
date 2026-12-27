//! Effective channel membership for agents: one predicate, shared by the
//! posting path (mention wake) and the read tools. An agent is an effective
//! member of a channel when it holds a `channel_members` row for the channel
//! directly, or — when the channel is public and has a parent category — a row
//! for that category. `direct` conversations and parent-less channels count
//! direct rows only. Every helper takes a connection, so the same SQL serves
//! the posting transaction and the tools' pool reads.

use sqlx::PgConnection;
use uuid::Uuid;

use shared::error::{AppError, AppResult};

/// One channel an agent is an effective member of.
pub struct MemberChannel {
    pub id: Uuid,
    pub name: Option<String>,
    pub kind: String,
}

/// One member of a channel, as a mention id: exactly one of the two is filled.
pub struct ChannelMember {
    pub account_id: Option<Uuid>,
    pub agent_id: Option<Uuid>,
}

/// Whether the agent is an effective member of the channel.
pub async fn agent_is_effective_member(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    channel_id: Uuid,
    agent_id: Uuid,
) -> AppResult<bool> {
    let row = sqlx::query!(
        r#"SELECT EXISTS (
               SELECT 1 FROM channel_members cm
               WHERE cm.tenant_id = $1 AND cm.agent_id = $3 AND (
                   cm.channel_id = $2
                   OR EXISTS (
                       SELECT 1 FROM channels c
                       WHERE c.tenant_id = $1 AND c.id = $2
                         AND NOT c.is_private AND c.parent_id = cm.channel_id
                   )
               )
           ) AS "member!""#,
        tenant_id,
        channel_id,
        agent_id
    )
    .fetch_one(conn)
    .await
    .map_err(AppError::Database)?;
    Ok(row.member)
}

/// The channels the agent is an effective member of, categories first, then
/// channels, then direct conversations.
pub async fn effective_channels_of_agent(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    agent_id: Uuid,
    limit: i64,
) -> AppResult<Vec<MemberChannel>> {
    let rows = sqlx::query!(
        r#"SELECT c.id, c.name, c.kind
           FROM channels c
           WHERE c.tenant_id = $1 AND c.archived_at IS NULL AND (
               EXISTS (
                   SELECT 1 FROM channel_members cm
                   WHERE cm.tenant_id = $1 AND cm.channel_id = c.id AND cm.agent_id = $2
               )
               OR (NOT c.is_private AND c.parent_id IS NOT NULL AND EXISTS (
                   SELECT 1 FROM channel_members cm
                   WHERE cm.tenant_id = $1 AND cm.channel_id = c.parent_id AND cm.agent_id = $2
               ))
           )
           ORDER BY c.kind, c.name, c.id
           LIMIT $3"#,
        tenant_id,
        agent_id,
        limit
    )
    .fetch_all(conn)
    .await
    .map_err(AppError::Database)?;
    Ok(rows
        .into_iter()
        .map(|row| MemberChannel {
            id: row.id,
            name: row.name,
            kind: row.kind,
        })
        .collect())
}

/// The effective members of a channel, deduplicated: direct rows plus, for a
/// public channel, the parent category's rows.
pub async fn effective_members_of_channel(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    channel_id: Uuid,
) -> AppResult<Vec<ChannelMember>> {
    let rows = sqlx::query!(
        r#"SELECT DISTINCT cm.account_id AS "account?", cm.agent_id AS "agent?"
           FROM channel_members cm
           WHERE cm.tenant_id = $1 AND (
               cm.channel_id = $2
               OR EXISTS (
                   SELECT 1 FROM channels c
                   WHERE c.tenant_id = $1 AND c.id = $2
                     AND NOT c.is_private AND c.parent_id = cm.channel_id
               )
           )"#,
        tenant_id,
        channel_id
    )
    .fetch_all(conn)
    .await
    .map_err(AppError::Database)?;
    Ok(rows
        .into_iter()
        .map(|row| ChannelMember {
            account_id: row.account,
            agent_id: row.agent,
        })
        .collect())
}
