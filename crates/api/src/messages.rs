//! The one door out: every message — human or agent, reply, root or question —
//! is posted through this module. `post` runs inside the caller's transaction:
//! the channel check, the insert, the `message/posted` log event and the mention
//! wake all commit together, so a message never exists without its log and its
//! wakes. `announce` runs after the commit: the WebSocket push, then starting
//! the sessions the mentions woke. A mention wakes an agent only when it is an
//! effective member of the channel (see `membership`), and at most
//! `limits.max_agent_mentions` agents per message, resolved from the settings
//! rows over the message's channel chain.

use sqlx::{PgConnection, Postgres, Transaction};
use uuid::Uuid;

use shared::cascade::{resolve_usize, Chain};
use shared::error::{AppError, AppResult, ErrorCode};
use shared::settings::SettingKey;
use shared::types::{Message, WsEvent};

use crate::membership;
use crate::queue::JobQueue;
use crate::routes::AppState;
use crate::sessions;
use crate::ws;

/// The defensive fallback of `limits.max_agent_mentions` when no row resolves:
/// only reachable in a hand-edited database, since every workspace holds a
/// seeded row for this key. The validated cap, never a catalogue lookup at
/// read time (Decision 2).
const FALLBACK_MAX_AGENT_MENTIONS: usize = 3;

/// Who writes a message: a person, or an agent through its session.
pub enum Author {
    Account(Uuid),
    Agent {
        agent_id: Uuid,
        session_id: Option<Uuid>,
    },
}

/// What `post` needs to write one message.
pub struct NewMessage<'a> {
    pub channel_id: Uuid,
    pub thread_root_id: Option<Uuid>,
    pub author: Author,
    pub kind: &'static str,
    pub body: &'a str,
}

/// What one post left behind: the message row and the sessions to start once
/// the transaction is committed.
pub struct Posted {
    pub message: Message,
    pub woken: Vec<Uuid>,
}

/// Writes one message inside the caller's transaction: channel check, insert,
/// log event, then the mention wake — membership-checked and capped. Returns
/// the message and the sessions to start after the commit.
pub async fn post(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: Uuid,
    new: NewMessage<'_>,
) -> AppResult<Posted> {
    let channel = sqlx::query!(
        r#"SELECT id, parent_id FROM channels WHERE id = $1 AND tenant_id = $2 AND archived_at IS NULL"#,
        new.channel_id,
        tenant_id
    )
    .fetch_optional(&mut **tx)
    .await
    .map_err(AppError::Database)?
    .ok_or_else(|| {
        AppError::coded(
            ErrorCode::ChannelNotFound,
            404,
            "channel not found".to_string(),
        )
    })?;

    let (actor_account_id, actor_agent_id, session_id) = match new.author {
        Author::Account(account_id) => (Some(account_id), None, None),
        Author::Agent {
            agent_id,
            session_id,
        } => (None, Some(agent_id), session_id),
    };

    let message = sqlx::query_as!(
        Message,
        r#"INSERT INTO messages
               (tenant_id, channel_id, thread_root_id, session_id, actor_account_id, actor_agent_id, kind, body)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
           RETURNING id, tenant_id, channel_id, thread_root_id, session_id, actor_account_id,
                     actor_agent_id, kind, body, payload, external_origin, created_at"#,
        tenant_id,
        new.channel_id,
        new.thread_root_id,
        session_id,
        actor_account_id,
        actor_agent_id,
        new.kind,
        new.body
    )
    .fetch_one(&mut **tx)
    .await
    .map_err(AppError::Database)?;

    sqlx::query!(
        r#"INSERT INTO events
               (tenant_id, channel_id, session_id, actor_account_id, actor_agent_id, category, type, data)
           VALUES ($1, $2, $3, $4, $5, 'message', 'posted', $6)"#,
        tenant_id,
        new.channel_id,
        session_id,
        actor_account_id,
        actor_agent_id,
        serde_json::json!({ "message_id": message.id, "chars": message.body.chars().count() })
    )
    .execute(&mut **tx)
    .await
    .map_err(AppError::Database)?;

    let mention_cap = mention_cap(tx, tenant_id, new.channel_id, channel.parent_id).await?;
    let mut woken = Vec::new();
    for agent_id in extract_mentions(new.body, mention_cap) {
        if !agent_can_be_woken(tx, tenant_id, new.channel_id, agent_id).await? {
            continue;
        }
        if let Some(session_id) =
            sessions::enqueue_mention(&mut *tx, tenant_id, agent_id, &message).await?
        {
            woken.push(session_id);
        }
    }
    Ok(Posted { message, woken })
}

/// The cap of agent mentions one message wakes, resolved from the settings rows
/// over the message's channel chain — channel → category → workspace; a
/// per-message cap needs no agent rung. Reads inside the caller's transaction,
/// so the cap is the one the posting transaction sees.
async fn mention_cap(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    channel_id: Uuid,
    category_id: Option<Uuid>,
) -> AppResult<usize> {
    let chain = Chain {
        category_id,
        channel_id: Some(channel_id),
        agent_id: None,
        workflow_id: None,
        step_key: None,
    };
    let rows =
        crate::settings::load_key_rows(conn, tenant_id, SettingKey::LimitsMaxAgentMentions).await?;
    Ok(resolve_usize(
        &rows,
        &chain,
        SettingKey::LimitsMaxAgentMentions,
        FALLBACK_MAX_AGENT_MENTIONS,
    ))
}

/// After the commit: push the message to the channel room, then queue the
/// sessions the mentions woke for the dispatcher task, which starts them. A
/// running execution never starts a session directly: that would make the
/// engine's futures reference themselves through the spawn bound. A queue
/// failure is logged, never propagated: the message is already posted.
///
/// Each queued wake logs a `session/queued` event before the push, so its
/// timestamp always precedes the `session/started` the dispatcher writes, however
/// fast it drains the queue; a logging failure is traced, never propagated.
///
/// When shadow mode is on (`FACTORY_QUEUE_SHADOW`), each wake is also enqueued to
/// the durable queue — best-effort, traced, never propagated — while only the
/// in-process push starts the execution (roadmap step 2). The attempt counter is
/// 1: replays do not exist yet (roadmap step 6).
pub async fn announce(state: &AppState, posted: &Posted) {
    ws::push_event(
        &state.ws_hub,
        posted.message.channel_id,
        &WsEvent::MessageCreated {
            channel_id: posted.message.channel_id,
            message: posted.message.clone(),
        },
    );
    for session_id in &posted.woken {
        let tenant_id = posted.message.tenant_id;
        if let Err(error) = sessions::log_event_of(
            state,
            tenant_id,
            *session_id,
            "session",
            "queued",
            serde_json::json!({}),
        )
        .await
        {
            tracing::error!(error = %error, %session_id, "could not log the queued wake");
        }
        let job = crate::queue::WakeJob {
            tenant_id,
            session_id: *session_id,
            attempt: 1,
        };
        if let Err(error) = state.in_process.send(&job, None).await {
            tracing::error!(error = %error, %session_id, "the start queue is closed; a mention wake was dropped");
        }
        if let Some(shadow) = &state.shadow_queue {
            match shadow.send(&job, None).await {
                Ok(()) => tracing::info!(
                    %tenant_id,
                    %session_id,
                    queue = crate::queue::QUEUE,
                    "shadow wake enqueued to the durable queue"
                ),
                Err(error) => tracing::warn!(
                    error = %error,
                    %tenant_id,
                    %session_id,
                    "shadow wake enqueue failed; the execution is unaffected"
                ),
            }
        }
    }
}

/// An agent is woken by a mention only when it exists, is not archived, and is
/// an effective member of the channel.
async fn agent_can_be_woken(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    channel_id: Uuid,
    agent_id: Uuid,
) -> AppResult<bool> {
    let row = sqlx::query!(
        r#"SELECT archived_at IS NULL AS "active!" FROM agents WHERE tenant_id = $1 AND id = $2"#,
        tenant_id,
        agent_id
    )
    .fetch_optional(&mut *conn)
    .await
    .map_err(AppError::Database)?;
    if !row.is_some_and(|row| row.active) {
        return Ok(false);
    }
    membership::agent_is_effective_member(conn, tenant_id, channel_id, agent_id).await
}

/// Agent ids mentioned in a body — `<@uuid>` — in order of first appearance,
/// deduplicated, capped at `cap`: the first ones mentioned wake, extra mentions
/// stay text. Anything else stays text.
pub fn extract_mentions(body: &str, cap: usize) -> Vec<Uuid> {
    let mut ids: Vec<Uuid> = Vec::new();
    let mut rest = body;
    while ids.len() < cap {
        let Some(start) = rest.find("<@") else {
            break;
        };
        let after = &rest[start + 2..];
        let Some(end) = after.find('>') else {
            break;
        };
        if let Ok(id) = Uuid::parse_str(&after[..end]) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        rest = &after[end + 1..];
    }
    ids
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mentions_are_extracted_in_order_of_appearance_and_deduplicated() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        let body = format!("hi <@{a}> and <@{b}> again <@{a}>");
        assert_eq!(extract_mentions(&body, 3), vec![a, b]);
    }

    #[test]
    fn mentions_are_capped_at_the_given_cap() {
        let ids: Vec<Uuid> = (0..5).map(|_| Uuid::new_v4()).collect();
        let body = ids
            .iter()
            .map(|id| format!("<@{id}>"))
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(extract_mentions(&body, 3), ids[..3].to_vec());
        assert_eq!(extract_mentions(&body, 1), ids[..1].to_vec());
        assert_eq!(extract_mentions(&body, 5), ids);
        assert_eq!(extract_mentions(&body, 0), Vec::<Uuid>::new());
    }

    #[test]
    fn what_is_not_a_uuid_mention_stays_text() {
        assert_eq!(extract_mentions("no mention here", 3), Vec::<Uuid>::new());
        assert_eq!(
            extract_mentions("<@not-a-uuid> and <@>", 3),
            Vec::<Uuid>::new()
        );
        assert_eq!(extract_mentions("<@unterminated", 3), Vec::<Uuid>::new());
    }

    #[test]
    fn the_fallback_cap_is_the_seeded_default() {
        let default = SettingKey::LimitsMaxAgentMentions
            .spec()
            .default
            .and_then(|value| value.to_json().as_i64())
            .and_then(|n| usize::try_from(n).ok());
        assert_eq!(
            default,
            Some(FALLBACK_MAX_AGENT_MENTIONS),
            "the defensive fallback drifts from the seeded default"
        );
    }
}

#[cfg(test)]
mod db_tests {
    //! Integration tests of the mention cap against a real database, skipped
    //! unless `FACTORY_TEST_DATABASE_URL` is set (same pattern as
    //! sessions/tests.rs: CI runs nextest with no Postgres). Point it at a
    //! disposable database.

    use super::*;
    use sqlx::PgPool;

    async fn test_pool() -> Option<PgPool> {
        let url = std::env::var("FACTORY_TEST_DATABASE_URL").ok()?;
        let pool = PgPool::connect(&url).await.ok()?;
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

    /// A real account row: `messages.actor_account_id` and
    /// `events.actor_account_id` have foreign keys to it.
    async fn new_account(pool: &PgPool) -> Uuid {
        let id = Uuid::new_v4();
        let email = format!("mentions-{id}@example.com");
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

    async fn new_channel(
        pool: &PgPool,
        tenant_id: Uuid,
        kind: &str,
        parent_id: Option<Uuid>,
        name: &str,
    ) -> Uuid {
        sqlx::query_scalar!(
            r#"INSERT INTO channels (tenant_id, kind, parent_id, name) VALUES ($1, $2, $3, $4) RETURNING id"#,
            tenant_id,
            kind,
            parent_id,
            name
        )
        .fetch_one(pool)
        .await
        .expect("channel insert")
    }

    async fn new_member_agent(pool: &PgPool, tenant_id: Uuid, channel_id: Uuid) -> Uuid {
        let agent_id = sqlx::query_scalar!(
            r#"INSERT INTO agents (tenant_id, name) VALUES ($1, 'mentioned') RETURNING id"#,
            tenant_id
        )
        .fetch_one(pool)
        .await
        .expect("agent insert");
        sqlx::query!(
            r#"INSERT INTO channel_members (tenant_id, channel_id, agent_id) VALUES ($1, $2, $3)"#,
            tenant_id,
            channel_id,
            agent_id
        )
        .execute(pool)
        .await
        .expect("membership insert");
        agent_id
    }

    /// Upserts the cap at one level of the chain (workspace when `channel_id`
    /// is `None`, that channel or category otherwise).
    async fn put_cap(pool: &PgPool, tenant_id: Uuid, channel_id: Option<Uuid>, cap: i64) {
        sqlx::query!(
            r#"INSERT INTO settings (tenant_id, channel_id, key, value)
               VALUES ($1, $2, 'limits.max_agent_mentions', $3)
               ON CONFLICT (tenant_id, channel_id, agent_id, workflow_id, step_key, key)
               DO UPDATE SET value = EXCLUDED.value"#,
            tenant_id,
            channel_id,
            serde_json::Value::from(cap)
        )
        .execute(pool)
        .await
        .expect("cap upsert");
    }

    async fn delete_cap(pool: &PgPool, tenant_id: Uuid, channel_id: Option<Uuid>) {
        sqlx::query!(
            r#"DELETE FROM settings
               WHERE tenant_id = $1 AND key = 'limits.max_agent_mentions'
                 AND channel_id IS NOT DISTINCT FROM $2
                 AND agent_id IS NULL AND workflow_id IS NULL AND step_key IS NULL"#,
            tenant_id,
            channel_id
        )
        .execute(pool)
        .await
        .expect("cap delete");
    }

    /// Posts one root message mentioning every agent and returns how many
    /// sessions the mentions woke.
    async fn post_and_count_woken(
        pool: &PgPool,
        tenant_id: Uuid,
        channel_id: Uuid,
        account_id: Uuid,
        agents: &[Uuid],
    ) -> usize {
        let body = agents
            .iter()
            .map(|id| format!("<@{id}>"))
            .collect::<Vec<_>>()
            .join(" ");
        let mut tx = pool.begin().await.expect("tx");
        let posted = post(
            &mut tx,
            tenant_id,
            NewMessage {
                channel_id,
                thread_root_id: None,
                author: Author::Account(account_id),
                kind: "text",
                body: &body,
            },
        )
        .await
        .expect("post");
        tx.commit().await.expect("commit");
        posted.woken.len()
    }

    #[tokio::test]
    async fn the_mention_cap_resolves_over_the_channel_chain() {
        let Some(pool) = test_pool().await else {
            return;
        };
        let tenant_id = new_workspace(&pool, "mention-cap-test").await;
        let account_id = new_account(&pool).await;
        let category_id = new_channel(&pool, tenant_id, "category", None, "Ops").await;
        let channel_id = new_channel(&pool, tenant_id, "channel", Some(category_id), "infra").await;
        let mut members = Vec::new();
        for _ in 0..4 {
            members.push(new_member_agent(&pool, tenant_id, channel_id).await);
        }

        put_cap(&pool, tenant_id, None, 4).await;
        put_cap(&pool, tenant_id, Some(category_id), 2).await;
        put_cap(&pool, tenant_id, Some(channel_id), 1).await;
        assert_eq!(
            post_and_count_woken(&pool, tenant_id, channel_id, account_id, &members).await,
            1,
            "the channel row is the most specific rung"
        );

        delete_cap(&pool, tenant_id, Some(channel_id)).await;
        assert_eq!(
            post_and_count_woken(&pool, tenant_id, channel_id, account_id, &members).await,
            2,
            "without a channel row the category row wins"
        );

        delete_cap(&pool, tenant_id, Some(category_id)).await;
        assert_eq!(
            post_and_count_woken(&pool, tenant_id, channel_id, account_id, &members).await,
            4,
            "without a category row the workspace row wins"
        );

        delete_cap(&pool, tenant_id, None).await;
        assert_eq!(
            post_and_count_woken(&pool, tenant_id, channel_id, account_id, &members).await,
            3,
            "without any row the defensive fallback applies (hand-edited database)"
        );
    }
}
