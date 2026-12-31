//! Integration tests of the session engine against a real database.
//!
//! Skipped unless `FACTORY_TEST_DATABASE_URL` is set, because CI runs nextest
//! with no Postgres. Point it at a disposable database, never the development
//! one, and see the README for the local setup.
//!
//! Every test creates its own workspace with fresh ids and never deletes it,
//! so the database must be disposable.

use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sqlx::PgPool;
use tokio::sync::Notify;
use uuid::Uuid;

use shared::crypto::{self, MasterKey};
use shared::error::{AppResult, ErrorCode};
use shared::model::{ChatMessage, ChatRequest, ChatResponse, ChatToolCall};
use shared::tool::{ToolLocation, ToolResult};
use shared::transcript::{Entry, ToolCall, Transcript};
use shared::types::{Session, SessionStatus, WsEvent};

use super::wake::start;
use super::{enqueue_mention, reconcile, remove_input};
use crate::auth::LogSender;
use crate::models::{Capability, Gateway, HttpClient, ModelProvider};
use crate::routes::AppState;
use crate::ws::WsHub;

const WAIT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(20);

/// A provider that answers instantly, or waits on a gate so the test can send
/// more inputs while a turn is in flight.
struct FakeProvider {
    calls: Arc<AtomicUsize>,
    requests: Arc<Mutex<Vec<Vec<ChatMessage>>>>,
    gate: Option<Arc<Notify>>,
    script: Arc<Mutex<VecDeque<Vec<ChatToolCall>>>>,
}

impl ModelProvider for FakeProvider {
    fn id(&self) -> &'static str {
        "fake"
    }

    fn name(&self) -> &'static str {
        "Fake"
    }

    fn capabilities(&self) -> &'static [Capability] {
        &[Capability::Chat]
    }

    fn models(&self) -> &'static [&'static str] {
        &["fake-1"]
    }

    fn chat<'a>(
        &'a self,
        _http: &'a HttpClient,
        _api_key: &'a str,
        req: ChatRequest,
    ) -> Pin<Box<dyn Future<Output = AppResult<ChatResponse>> + Send + 'a>> {
        Box::pin(async move {
            let index = self.calls.fetch_add(1, Ordering::SeqCst);
            if let Ok(mut requests) = self.requests.lock() {
                requests.push(req.messages.clone());
            }
            if index == 0 {
                if let Some(gate) = &self.gate {
                    gate.notified().await;
                }
            }
            let calls = self
                .script
                .lock()
                .ok()
                .and_then(|mut script| script.pop_front())
                .unwrap_or_default();
            Ok(ChatResponse {
                model: req.model,
                content: "the answer".to_string(),
                calls,
                prompt_tokens: 1,
                completion_tokens: 1,
                total_tokens: 2,
                cost_eur: None,
                latency_ms: 1,
            })
        })
    }
}

/// The rows one test owns, so a failure names them.
struct Ids {
    tenant: Uuid,
    account: Uuid,
    agent: Uuid,
    channel: Uuid,
    root: Uuid,
}

struct Fixture {
    state: AppState,
    pool: PgPool,
    tenant_id: Uuid,
    account_id: Uuid,
    agent_id: Uuid,
    channel_id: Uuid,
    root_id: Uuid,
    calls: Arc<AtomicUsize>,
    requests: Arc<Mutex<Vec<Vec<ChatMessage>>>>,
}

/// Writes the rows of one test: a workspace, its owner, an agent, a channel, the
/// root message of a thread, and a provider key.
async fn seed(pool: &PgPool, ids: &Ids, ciphertext: &[u8]) {
    let tenant_id = ids.tenant;
    let account_id = ids.account;
    let agent_id = ids.agent;
    let channel_id = ids.channel;
    let root_id = ids.root;
    sqlx::query!(
        r#"INSERT INTO workspaces (id, name) VALUES ($1, $2)"#,
        tenant_id,
        format!("test {tenant_id}")
    )
    .execute(pool)
    .await
    .expect("a fixture row");
    sqlx::query!(
        r#"INSERT INTO accounts (id, email, name, unique_username) VALUES ($1, $2, $3, $4)"#,
        account_id,
        format!("{account_id}@test.dev"),
        "Tester",
        format!("tester_{}", &account_id.simple().to_string()[..8])
    )
    .execute(pool)
    .await
    .expect("a fixture row");
    sqlx::query!(
        r#"INSERT INTO workspace_members (tenant_id, account_id, role) VALUES ($1, $2, 'owner')"#,
        tenant_id,
        account_id
    )
    .execute(pool)
    .await
    .expect("a fixture row");
    sqlx::query!(
        r#"INSERT INTO agents (tenant_id, id, name, mission, status) VALUES ($1, $2, 'Watcher', 'Watch the deployments.', 'active')"#,
        tenant_id,
        agent_id
    )
    .execute(pool)
    .await
    .expect("a fixture row");
    sqlx::query!(
        r#"INSERT INTO channels (tenant_id, id, kind, name, is_private) VALUES ($1, $2, 'channel', 'infra', false)"#,
        tenant_id,
        channel_id
    )
    .execute(pool)
    .await
    .expect("a fixture row");
    sqlx::query!(
        r#"INSERT INTO messages (tenant_id, id, channel_id, actor_account_id, kind, body)
           VALUES ($1, $2, $3, $4, 'text', 'which service is down?')"#,
        tenant_id,
        root_id,
        channel_id,
        account_id
    )
    .execute(pool)
    .await
    .expect("a fixture row");
    sqlx::query!(
        r#"INSERT INTO secrets (tenant_id, name, ciphertext, key_version, provider)
           VALUES ($1, 'fake', $2, 1, 'fake')"#,
        tenant_id,
        ciphertext
    )
    .execute(pool)
    .await
    .expect("a fixture row");
}

/// The lease a test process holds unless a test overrides it: a per-test owner
/// id, so two fixtures never share one, and the D5 default timings.
fn test_lease() -> super::Lease {
    super::Lease {
        owner: Uuid::new_v4(),
        ttl: chrono::Duration::seconds(30),
        heartbeat: chrono::Duration::seconds(5),
    }
}

/// Nothing to run without a database: the CI has none.
async fn fixture(gate: Option<Arc<Notify>>, script: Vec<Vec<ChatToolCall>>) -> Option<Fixture> {
    fixture_with_lease(gate, script, test_lease()).await
}

/// The fixture with an explicit lease, for the tests that exercise the lease
/// timings themselves.
async fn fixture_with_lease(
    gate: Option<Arc<Notify>>,
    script: Vec<Vec<ChatToolCall>>,
    lease: super::Lease,
) -> Option<Fixture> {
    let Ok(url) = std::env::var("FACTORY_TEST_DATABASE_URL") else {
        return None;
    };
    let pool = PgPool::connect(&url).await.expect("the test database");
    sqlx::migrate!("../../migrations")
        .run(&pool)
        .await
        .expect("the migrations");

    let ids = Ids {
        tenant: Uuid::new_v4(),
        account: Uuid::new_v4(),
        agent: Uuid::new_v4(),
        channel: Uuid::new_v4(),
        root: Uuid::new_v4(),
    };
    let master_key = MasterKey::from_hex(&"1".repeat(64)).expect("a master key");
    let ciphertext = crypto::encrypt(b"sk-fake", &master_key).expect("a ciphertext");
    seed(&pool, &ids, &ciphertext).await;

    let calls = Arc::new(AtomicUsize::new(0));
    let requests = Arc::new(Mutex::new(Vec::new()));
    let gateway = Gateway::with_providers(vec![Arc::new(FakeProvider {
        calls: calls.clone(),
        requests: requests.clone(),
        gate,
        script: Arc::new(Mutex::new(script.into())),
    })]);
    let (starts_tx, starts_rx) = tokio::sync::mpsc::channel(64);
    let state = AppState {
        pool: pool.clone(),
        email_sender: Arc::new(LogSender),
        access_secret: "test-secret".to_string(),
        hash_pepper: "test-pepper".to_string(),
        master_key,
        gateway,
        ws_hub: WsHub::default(),
        stops: super::Stops::default(),
        in_process: crate::queue::InProcess::new(starts_tx),
        shadow_queue: None,
        lease,
    };
    tokio::spawn(super::dispatch_starts(state.clone(), starts_rx));
    Some(Fixture {
        state,
        pool,
        tenant_id: ids.tenant,
        account_id: ids.account,
        agent_id: ids.agent,
        channel_id: ids.channel,
        root_id: ids.root,
        calls,
        requests,
    })
}

impl Fixture {
    /// Opens a session without starting its execution: the shape a restart finds,
    /// where the row says `running` and nobody holds it.
    async fn mention_without_start(&self, body: &str) -> Uuid {
        let mut tx = self.pool.begin().await.expect("a transaction");
        let message = sqlx::query_as!(
            shared::types::Message,
            r#"INSERT INTO messages (tenant_id, channel_id, thread_root_id, actor_account_id, kind, body)
               VALUES ($1, $2, $3, $4, 'text', $5)
               RETURNING id, tenant_id, channel_id, thread_root_id, session_id, actor_account_id,
                         actor_agent_id, kind, body, payload, external_origin, created_at"#,
            self.tenant_id,
            self.channel_id,
            self.root_id,
            self.account_id,
            body
        )
        .fetch_one(&mut *tx)
        .await
        .expect("a message");
        let opened = enqueue_mention(&mut tx, self.tenant_id, self.agent_id, &message)
            .await
            .expect("a queue entry");
        tx.commit().await.expect("a commit");
        let session_id = self.session_id(opened, self.root_id).await;
        session_id
    }

    async fn mention_in_new_thread_without_start(&self, body: &str) -> Uuid {
        let mut tx = self.pool.begin().await.expect("a transaction");
        let root = sqlx::query_as!(
            shared::types::Message,
            r#"INSERT INTO messages (tenant_id, channel_id, actor_account_id, kind, body)
               VALUES ($1, $2, $3, 'text', $4)
               RETURNING id, tenant_id, channel_id, thread_root_id, session_id, actor_account_id,
                         actor_agent_id, kind, body, payload, external_origin, created_at"#,
            self.tenant_id,
            self.channel_id,
            self.account_id,
            body
        )
        .fetch_one(&mut *tx)
        .await
        .expect("a root message");
        let opened = enqueue_mention(&mut tx, self.tenant_id, self.agent_id, &root)
            .await
            .expect("a queue entry");
        tx.commit().await.expect("a commit");
        self.session_id(opened, root.id).await
    }

    /// Posts a root message in the channel and mentions the agent there, which
    /// opens a session in a new thread.
    async fn mention_in_new_thread(&self, body: &str) -> Uuid {
        let mut tx = self.pool.begin().await.expect("a transaction");
        let root = sqlx::query_as!(
            shared::types::Message,
            r#"INSERT INTO messages (tenant_id, channel_id, actor_account_id, kind, body)
               VALUES ($1, $2, $3, 'text', $4)
               RETURNING id, tenant_id, channel_id, thread_root_id, session_id, actor_account_id,
                         actor_agent_id, kind, body, payload, external_origin, created_at"#,
            self.tenant_id,
            self.channel_id,
            self.account_id,
            body
        )
        .fetch_one(&mut *tx)
        .await
        .expect("a root message");
        let opened = enqueue_mention(&mut tx, self.tenant_id, self.agent_id, &root)
            .await
            .expect("a queue entry");
        tx.commit().await.expect("a commit");
        let session_id = self.session_id(opened, self.root_id).await;
        start(&self.state, self.tenant_id, session_id)
            .await
            .expect("a start");
        session_id
    }

    /// Posts a message in the thread that mentions the agent, in one transaction,
    /// and returns the session it landed in.
    async fn mention(&self, body: &str) -> Uuid {
        let mut tx = self.pool.begin().await.expect("a transaction");
        let message = sqlx::query_as!(
            shared::types::Message,
            r#"INSERT INTO messages (tenant_id, channel_id, thread_root_id, actor_account_id, kind, body)
               VALUES ($1, $2, $3, $4, 'text', $5)
               RETURNING id, tenant_id, channel_id, thread_root_id, session_id, actor_account_id,
                         actor_agent_id, kind, body, payload, external_origin, created_at"#,
            self.tenant_id,
            self.channel_id,
            self.root_id,
            self.account_id,
            body
        )
        .fetch_one(&mut *tx)
        .await
        .expect("a message");
        let opened = enqueue_mention(&mut tx, self.tenant_id, self.agent_id, &message)
            .await
            .expect("a queue entry");
        tx.commit().await.expect("a commit");
        match opened {
            Some(session_id) => {
                start(&self.state, self.tenant_id, session_id)
                    .await
                    .expect("a start");
                session_id
            }
            None => self.session_id(None, self.root_id).await,
        }
    }

    async fn session_id(&self, opened: Option<Uuid>, thread_root_id: Uuid) -> Uuid {
        if let Some(session_id) = opened {
            return session_id;
        }
        sqlx::query_scalar!(
            r#"SELECT id FROM agent_sessions
               WHERE tenant_id = $1 AND thread_root_id = $2 AND agent_id = $3 AND archived_at IS NULL"#,
            self.tenant_id,
            thread_root_id,
            self.agent_id
        )
        .fetch_one(&self.pool)
        .await
        .expect("the session of the thread")
    }

    async fn wait_for(&self, session_id: Uuid, statuses: &[SessionStatus]) -> Session {
        let deadline = tokio::time::Instant::now() + WAIT;
        loop {
            let session = super::load(&self.state, self.tenant_id, session_id)
                .await
                .expect("a session");
            if statuses.contains(&session.status) {
                return session;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "session {session_id} stayed {:?}",
                session.status
            );
            tokio::time::sleep(POLL).await;
        }
    }

    async fn messages_of(&self, session_id: Uuid) -> Vec<(String, String, serde_json::Value)> {
        sqlx::query!(
            r#"SELECT kind, body, payload FROM messages WHERE tenant_id = $1 AND session_id = $2 ORDER BY created_at"#,
            self.tenant_id,
            session_id
        )
        .fetch_all(&self.pool)
        .await
        .expect("the messages of the session")
        .into_iter()
        .map(|row| (row.kind, row.body, row.payload))
        .collect()
    }

    async fn answers(&self, session_id: Uuid) -> Vec<String> {
        sqlx::query_scalar!(
            r#"SELECT body FROM messages
               WHERE tenant_id = $1 AND session_id = $2 AND kind = 'text'
               ORDER BY created_at"#,
            self.tenant_id,
            session_id
        )
        .fetch_all(&self.pool)
        .await
        .expect("the answers")
    }

    /// The lifecycle events of a session, oldest first: what the wake path logs,
    /// without the model and tool noise.
    async fn session_events(
        &self,
        session_id: Uuid,
    ) -> Vec<(String, serde_json::Value, chrono::DateTime<chrono::Utc>)> {
        sqlx::query!(
            r#"SELECT type AS event_type, data, created_at FROM events
               WHERE tenant_id = $1 AND session_id = $2 AND category = 'session'
               ORDER BY created_at, id"#,
            self.tenant_id,
            session_id
        )
        .fetch_all(&self.pool)
        .await
        .expect("the session events")
        .into_iter()
        .map(|row| (row.event_type, row.data, row.created_at))
        .collect()
    }

    /// Waits for the lifecycle events of a session: the finished event is written
    /// just after the status that closes the execution, so the row alone does not
    /// say whether it landed yet.
    async fn wait_for_events(
        &self,
        session_id: Uuid,
        count: usize,
    ) -> Vec<(String, serde_json::Value, chrono::DateTime<chrono::Utc>)> {
        let deadline = tokio::time::Instant::now() + WAIT;
        loop {
            let events = self.session_events(session_id).await;
            if events.len() >= count {
                return events;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "session {session_id} logged {} events, expected {count}",
                events.len()
            );
            tokio::time::sleep(POLL).await;
        }
    }

    /// Mentions the agent in the thread, then announces the wake like the posting
    /// path does once its transaction is committed: the queue push, and the
    /// dispatcher task starts the session.
    async fn mention_announced(&self, body: &str) -> Uuid {
        let mut tx = self.pool.begin().await.expect("a transaction");
        let message = sqlx::query_as!(
            shared::types::Message,
            r#"INSERT INTO messages (tenant_id, channel_id, thread_root_id, actor_account_id, kind, body)
               VALUES ($1, $2, $3, $4, 'text', $5)
               RETURNING id, tenant_id, channel_id, thread_root_id, session_id, actor_account_id,
                         actor_agent_id, kind, body, payload, external_origin, created_at"#,
            self.tenant_id,
            self.channel_id,
            self.root_id,
            self.account_id,
            body
        )
        .fetch_one(&mut *tx)
        .await
        .expect("a message");
        let opened = enqueue_mention(&mut tx, self.tenant_id, self.agent_id, &message)
            .await
            .expect("a queue entry");
        tx.commit().await.expect("a commit");
        let woken: Vec<Uuid> = opened.into_iter().collect();
        let session_id = self.session_id(opened, self.root_id).await;
        crate::messages::announce(&self.state, &crate::messages::Posted { message, woken }).await;
        session_id
    }
}

/// A tool of the registry, found by its location so the test never names one:
/// the engine must not either.
fn tool_at(location: ToolLocation) -> String {
    crate::tools::specs()
        .into_iter()
        .find(|spec| spec.location == location)
        .expect("a tool with that location")
        .name
}

fn publish_call(id: &str, message: &str) -> ChatToolCall {
    ChatToolCall {
        id: id.to_string(),
        name: crate::tools::PUBLISH_TOOL.to_string(),
        arguments: serde_json::json!({ "message": message }).to_string(),
    }
}

fn waiting_tool() -> String {
    crate::tools::specs()
        .into_iter()
        .find(|spec| spec.location == ToolLocation::Client)
        .expect("a client tool")
        .name
}

/// What people told the session, the engine's own reminders aside.
fn told(transcript: &Transcript) -> Vec<&str> {
    transcript
        .entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::User { text, .. }
                if text != super::execute::NOTHING_SAID && text != super::execute::REMINDER =>
            {
                Some(text.as_str())
            }
            _ => None,
        })
        .collect()
}

fn roles(transcript: &Transcript) -> Vec<&'static str> {
    transcript.entries.iter().map(Entry::role).collect()
}

#[tokio::test]
async fn a_mention_on_a_finished_session_revives_it() {
    let Some(fixture) = fixture(None, Vec::new()).await else {
        return;
    };
    let session_id = fixture.mention("first <@agent>").await;
    let first = fixture
        .wait_for(session_id, &[SessionStatus::Done, SessionStatus::Failed])
        .await;
    assert_eq!(first.status, SessionStatus::Done);

    fixture.mention("second <@agent>").await;
    let second = fixture
        .wait_for(session_id, &[SessionStatus::Done, SessionStatus::Failed])
        .await;
    assert_eq!(second.status, SessionStatus::Done);
    assert_eq!(
        fixture.calls.load(Ordering::SeqCst),
        4,
        "the mention revives the session in its own transaction, so a second execution starts (two turns each, the second one being the reminder)"
    );
    assert_eq!(
        told(&second.transcript),
        vec!["first <@agent>", "second <@agent>"]
    );
}

#[tokio::test]
async fn a_mention_runs_one_turn_and_publishes_the_answer_in_the_thread() {
    let Some(fixture) = fixture(None, vec![vec![publish_call("call_1", "the api is down")]]).await
    else {
        return;
    };
    let session_id = fixture.mention("which service is down? <@agent>").await;

    let session = fixture
        .wait_for(session_id, &[SessionStatus::Done, SessionStatus::Failed])
        .await;
    assert_eq!(session.status, SessionStatus::Done);
    assert_eq!(
        roles(&session.transcript),
        vec!["user", "assistant", "tool", "assistant"],
        "the publish turn, then the turn that ends the execution without a reminder"
    );
    assert!(session.pending_inputs.is_empty(), "the queue was drained");
    assert!(session.transcript.validate().is_ok());
    assert_eq!(
        fixture.answers(session_id).await,
        vec!["the api is down".to_string()],
        "what the session published lands in the thread, not its final text"
    );
    assert_eq!(session.thread_root_id, Some(fixture.root_id));
    assert_eq!(
        fixture.calls.load(Ordering::SeqCst),
        2,
        "one turn publishes, the next one ends the execution"
    );

    let posted = sqlx::query!(
        r#"SELECT thread_root_id FROM messages WHERE tenant_id = $1 AND session_id = $2"#,
        fixture.tenant_id,
        session_id
    )
    .fetch_one(&fixture.pool)
    .await
    .expect("the posted message");
    assert_eq!(posted.thread_root_id, Some(fixture.root_id));
}

#[tokio::test]
async fn a_wake_announced_after_the_commit_logs_queued_started_and_finished() {
    let Some(fixture) = fixture(None, Vec::new()).await else {
        return;
    };
    let session_id = fixture
        .mention_announced("which service is down? <@agent>")
        .await;
    let session = fixture
        .wait_for(session_id, &[SessionStatus::Done, SessionStatus::Failed])
        .await;
    assert_eq!(session.status, SessionStatus::Done);

    let events = fixture.wait_for_events(session_id, 3).await;
    let types: Vec<&str> = events
        .iter()
        .map(|(event_type, _, _)| event_type.as_str())
        .collect();
    assert_eq!(
        types,
        vec!["queued", "started", "finished"],
        "the wake is queued, started by the dispatcher, then finished"
    );
    assert!(
        events[0].2 <= events[1].2 && events[1].2 <= events[2].2,
        "the database timestamps order the lifecycle"
    );
    assert_eq!(
        events[0].1,
        serde_json::json!({}),
        "a queued wake carries ids, never content"
    );
    assert_eq!(
        events[1].1["agent_id"],
        serde_json::json!(fixture.agent_id),
        "the started event keeps its agent fact"
    );
    assert_eq!(
        events[2].1["status"],
        serde_json::json!("done"),
        "the finished event carries how the execution ended"
    );
}

/// Shadow mode (roadmap step 2): the wake is enqueued to the durable pgmq queue
/// while the in-process path still executes, and the payload matches the job.
#[tokio::test]
async fn a_shadow_wake_enqueues_to_pgmq_while_the_in_process_path_executes() {
    let Some(mut fixture) = fixture(None, Vec::new()).await else {
        return;
    };
    crate::queue::ensure_pgmq(&fixture.pool)
        .await
        .expect("the pgmq queue");
    fixture.state.shadow_queue = Some(crate::queue::Pgmq::new(fixture.pool.clone()));

    let session_id = fixture
        .mention_announced("which service is down? <@agent>")
        .await;
    let session = fixture
        .wait_for(session_id, &[SessionStatus::Done, SessionStatus::Failed])
        .await;
    assert_eq!(
        session.status,
        SessionStatus::Done,
        "the in-process path still executes the wake"
    );

    let rows = crate::queue::shadow_rows(&fixture.pool, session_id).await;
    assert_eq!(
        rows.len(),
        1,
        "the same wake is also enqueued to the durable queue"
    );
    assert_eq!(
        rows[0].1,
        serde_json::json!({
            "tenant_id": fixture.tenant_id,
            "session_id": session_id,
            "attempt": 1,
        }),
        "the shadow payload is the validated job shape"
    );
    crate::queue::delete_shadow_rows(&fixture.pool, session_id).await;
}

/// The flag off changes nothing: the execution runs as before and the durable
/// queue stays empty for the wake.
#[tokio::test]
async fn a_wake_without_the_shadow_flag_enqueues_nothing_to_pgmq() {
    let Some(fixture) = fixture(None, Vec::new()).await else {
        return;
    };
    crate::queue::ensure_pgmq(&fixture.pool)
        .await
        .expect("the pgmq queue");

    let session_id = fixture
        .mention_announced("which service is down? <@agent>")
        .await;
    let session = fixture
        .wait_for(session_id, &[SessionStatus::Done, SessionStatus::Failed])
        .await;
    assert_eq!(session.status, SessionStatus::Done);
    assert!(
        crate::queue::shadow_rows(&fixture.pool, session_id)
            .await
            .is_empty(),
        "shadow mode is off: nothing reaches the durable queue"
    );
}

#[tokio::test]
async fn a_stopped_session_logs_a_finished_event() {
    let Some(fixture) = fixture(None, Vec::new()).await else {
        return;
    };
    let session_id = fixture.mention_without_start("hello <@agent>").await;
    let stopped = super::stop(&fixture.state, fixture.tenant_id, session_id)
        .await
        .expect("a stop");
    assert_eq!(stopped.status, SessionStatus::Cancelled);

    let events = fixture.wait_for_events(session_id, 1).await;
    assert_eq!(
        events.len(),
        1,
        "no execution ever started, so only the close is logged"
    );
    assert_eq!(events[0].0, "finished");
    assert_eq!(events[0].1["status"], serde_json::json!("cancelled"));
}

#[tokio::test]
async fn a_failed_execution_logs_a_finished_event_with_its_error_code() {
    let forever: Vec<Vec<ChatToolCall>> = (0..20)
        .map(|turn| {
            vec![ChatToolCall {
                id: format!("call_{turn}"),
                name: "nonexistent".to_string(),
                arguments: "{}".to_string(),
            }]
        })
        .collect();
    let Some(fixture) = fixture(None, forever).await else {
        return;
    };
    let session_id = fixture.mention("loop forever <@agent>").await;
    let session = fixture
        .wait_for(session_id, &[SessionStatus::Done, SessionStatus::Failed])
        .await;
    assert_eq!(session.status, SessionStatus::Failed);

    let events = fixture.wait_for_events(session_id, 2).await;
    let finished = events
        .iter()
        .find(|(event_type, _, _)| event_type == "finished")
        .expect("a finished event");
    assert_eq!(finished.1["status"], serde_json::json!("failed"));
    assert_eq!(
        finished.1["error_code"],
        serde_json::json!("session.too_many_steps")
    );
}

#[tokio::test]
async fn a_session_keeps_the_instructions_it_was_born_with() {
    let Some(fixture) = fixture(
        None,
        vec![
            vec![publish_call("call_1", "first answer")],
            vec![],
            vec![publish_call("call_2", "second answer")],
            vec![],
        ],
    )
    .await
    else {
        return;
    };
    let session_id = fixture.mention("first <@agent>").await;
    let first = fixture
        .wait_for(session_id, &[SessionStatus::Done, SessionStatus::Failed])
        .await;
    assert_eq!(first.status, SessionStatus::Done);

    let stored = sqlx::query_scalar!(
        r#"SELECT system_prompt FROM agent_sessions WHERE id = $1 AND tenant_id = $2"#,
        session_id,
        fixture.tenant_id
    )
    .fetch_one(&fixture.pool)
    .await
    .expect("the session row")
    .expect("the instructions were stored before the first execution");
    assert!(
        stored.contains(&format!("<@{}>", fixture.agent_id)),
        "the session knows which agent it is"
    );
    assert!(stored.contains("Watcher"), "and its name");
    assert!(stored.contains("Watch the deployments."), "and its mission");

    sqlx::query!(
        r#"UPDATE agents SET mission = 'A brand new mission.' WHERE id = $1 AND tenant_id = $2"#,
        fixture.agent_id,
        fixture.tenant_id
    )
    .execute(&fixture.pool)
    .await
    .expect("the mission edit");

    fixture.mention("second <@agent>").await;
    let deadline = tokio::time::Instant::now() + WAIT;
    while fixture.calls.load(Ordering::SeqCst) < 4 {
        assert!(
            tokio::time::Instant::now() < deadline,
            "the second execution never ran"
        );
        tokio::time::sleep(POLL).await;
    }
    let second = fixture
        .wait_for(session_id, &[SessionStatus::Done, SessionStatus::Failed])
        .await;
    assert_eq!(second.status, SessionStatus::Done);

    let requests = fixture.requests.lock().expect("the recorded requests");
    let system = requests
        .last()
        .and_then(|messages| messages.first())
        .expect("a system message");
    assert_eq!(system.role, "system");
    assert!(
        system.content.contains("Watch the deployments."),
        "the execution still reads the mission it was born with"
    );
    assert!(
        !system.content.contains("A brand new mission."),
        "editing an agent never re-instructs a session that exists"
    );
}

#[tokio::test]
async fn an_execution_publishes_once_and_the_second_call_is_an_error_result() {
    let Some(fixture) = fixture(
        None,
        vec![
            vec![publish_call("call_1", "the api is down")],
            vec![publish_call("call_2", "the api is still down")],
            vec![],
        ],
    )
    .await
    else {
        return;
    };
    let session_id = fixture.mention("which service is down? <@agent>").await;

    let session = fixture
        .wait_for(session_id, &[SessionStatus::Done, SessionStatus::Failed])
        .await;
    assert_eq!(session.status, SessionStatus::Done);
    assert_eq!(
        fixture.answers(session_id).await,
        vec!["the api is down".to_string()],
        "one execution writes one message, not one per call"
    );
    let refused = session
        .transcript
        .entries
        .iter()
        .find_map(|entry| match entry {
            Entry::Tool {
                call_id,
                content,
                is_error,
                ..
            } if call_id == "call_2" => Some((content.clone(), *is_error)),
            _ => None,
        })
        .expect("the second call got a result");
    assert!(refused.1, "the second publish is an error result");
    assert!(
        refused.0.contains("already published"),
        "the model is told why: {}",
        refused.0
    );
}

#[tokio::test]
async fn inputs_arriving_during_a_turn_cost_one_extra_request_not_one_each() {
    let gate = Arc::new(Notify::new());
    let Some(fixture) = fixture(Some(gate.clone()), Vec::new()).await else {
        return;
    };
    let session_id = fixture.mention("first <@agent>").await;

    let deadline = tokio::time::Instant::now() + WAIT;
    while fixture.calls.load(Ordering::SeqCst) == 0 {
        assert!(tokio::time::Instant::now() < deadline, "no call in flight");
        tokio::time::sleep(POLL).await;
    }
    fixture.mention("second <@agent>").await;
    fixture.mention("third <@agent>").await;
    gate.notify_one();

    let session = fixture
        .wait_for(session_id, &[SessionStatus::Done, SessionStatus::Failed])
        .await;
    assert_eq!(session.status, SessionStatus::Done);
    assert_eq!(
        fixture.calls.load(Ordering::SeqCst),
        3,
        "the two queued inputs travel in a single second request, which the reminder follows"
    );
    let requests = fixture.requests.lock().expect("the recorded requests");
    let second: Vec<&str> = requests[1]
        .iter()
        .filter(|message| message.role == "user")
        .map(|message| message.content.as_str())
        .collect();
    assert_eq!(
        second,
        vec!["first <@agent>", "second <@agent>", "third <@agent>"],
        "the history carries the first input, the two others arrived together"
    );
    drop(requests);
    assert_eq!(
        roles(&session.transcript),
        vec![
            "user",
            "assistant",
            "user",
            "user",
            "assistant",
            "user",
            "assistant"
        ],
        "the two queued inputs travel together, then the reminder asks for a message"
    );
}

#[tokio::test]
async fn an_input_taken_back_out_of_the_queue_never_reaches_the_transcript() {
    let gate = Arc::new(Notify::new());
    let Some(fixture) = fixture(Some(gate.clone()), Vec::new()).await else {
        return;
    };
    let session_id = fixture.mention("first <@agent>").await;

    let deadline = tokio::time::Instant::now() + WAIT;
    while fixture.calls.load(Ordering::SeqCst) == 0 {
        assert!(tokio::time::Instant::now() < deadline, "no call in flight");
        tokio::time::sleep(POLL).await;
    }
    fixture.mention("a typo <@agent>").await;

    let queued = super::load(&fixture.state, fixture.tenant_id, session_id)
        .await
        .expect("a session");
    let input_id = queued
        .pending_inputs
        .entries
        .last()
        .expect("a queued input")
        .id();
    let after = remove_input(&fixture.state, fixture.tenant_id, session_id, input_id)
        .await
        .expect("a removal");
    assert!(
        after.pending_inputs.entries.is_empty(),
        "the input left the queue"
    );
    assert!(
        matches!(
            remove_input(&fixture.state, fixture.tenant_id, session_id, input_id).await,
            Err(ref error) if error.code() == ErrorCode::SessionInputNotFound.as_str()
        ),
        "removing the same input twice is refused"
    );

    gate.notify_one();
    let session = fixture
        .wait_for(session_id, &[SessionStatus::Done, SessionStatus::Failed])
        .await;
    assert_eq!(session.status, SessionStatus::Done);
    assert_eq!(
        fixture.calls.load(Ordering::SeqCst),
        2,
        "the removed input is not worth a second request; the reminder is the second"
    );
    assert_eq!(told(&session.transcript), vec!["first <@agent>"]);
    assert_eq!(
        roles(&session.transcript),
        vec!["user", "assistant", "user", "assistant"]
    );
}

#[tokio::test]
async fn a_call_without_a_tool_gets_an_error_result_and_the_turn_continues() {
    let call = ChatToolCall {
        id: "call_1".to_string(),
        name: "nonexistent".to_string(),
        arguments: "{}".to_string(),
    };
    let Some(fixture) = fixture(None, vec![vec![call]]).await else {
        return;
    };
    let session_id = fixture.mention("hello <@agent>").await;

    let session = fixture
        .wait_for(session_id, &[SessionStatus::Done, SessionStatus::Failed])
        .await;
    assert_eq!(session.status, SessionStatus::Done);
    assert_eq!(
        roles(&session.transcript),
        vec![
            "user",
            "assistant",
            "tool",
            "assistant",
            "user",
            "assistant"
        ],
        "the error result keeps the turn going, then the reminder asks for a message"
    );
    assert!(session.transcript.validate().is_ok());
    match &session.transcript.entries[2] {
        Entry::Tool {
            name,
            content,
            is_error,
            ..
        } => {
            assert_eq!(name, "nonexistent");
            assert!(is_error);
            assert!(content.contains("unknown tool"));
        }
        other => panic!("expected a tool result, got {other:?}"),
    }
    assert_eq!(fixture.calls.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn a_question_stops_the_session_and_the_answer_resumes_it() {
    let question = ChatToolCall {
        id: "call_1".to_string(),
        name: waiting_tool(),
        arguments: "{\"question\":\"prod or staging?\"}".to_string(),
    };
    let Some(fixture) = fixture(None, vec![vec![question]]).await else {
        return;
    };
    let session_id = fixture.mention("which one is broken? <@agent>").await;

    let waiting = fixture
        .wait_for(
            session_id,
            &[SessionStatus::WaitingUser, SessionStatus::Failed],
        )
        .await;
    assert_eq!(waiting.status, SessionStatus::WaitingUser);
    assert!(waiting.transcript.validate().is_ok());
    assert_eq!(waiting.transcript.unanswered_calls().len(), 1);
    assert_eq!(fixture.calls.load(Ordering::SeqCst), 1);

    assert_eq!(
        fixture.messages_of(session_id).await,
        vec![(
            "question".to_string(),
            "prod or staging?".to_string(),
            serde_json::json!({})
        )],
        "the question enters the thread, where people read it"
    );

    let resumed = super::answer(
        &fixture.state,
        fixture.tenant_id,
        session_id,
        fixture.account_id,
        "staging".to_string(),
    )
    .await
    .expect("an answer");
    let done = fixture
        .wait_for(session_id, &[SessionStatus::Done, SessionStatus::Failed])
        .await;
    assert_eq!(done.status, SessionStatus::Done);
    assert_eq!(done.transcript.unanswered_calls().len(), 0);
    let messages = fixture.messages_of(session_id).await;
    assert_eq!(messages.len(), 1, "one message carries the whole exchange");
    let (kind, body, payload) = &messages[0];
    assert_eq!(kind, "question");
    assert_eq!(body, "prod or staging?");
    assert_eq!(
        payload["answer"]["text"], "staging",
        "the answer is written into the question message, whoever answered"
    );
    assert_eq!(
        payload["answer"]["by"],
        serde_json::json!(fixture.account_id),
        "the answer keeps who gave it"
    );
    assert_eq!(
        roles(&done.transcript),
        vec![
            "user",
            "assistant",
            "tool",
            "assistant",
            "user",
            "assistant"
        ],
        "the answer resolves the call, then the reminder asks for a message"
    );
    assert_eq!(fixture.answers(session_id).await, Vec::<String>::new());
    assert!(resumed.id == session_id);
}

#[tokio::test]
async fn the_reader_tool_never_leaves_the_thread_of_its_session() {
    let Some(fixture) = fixture(None, Vec::new()).await else {
        return;
    };
    let session_id = fixture.mention("FIRST THREAD <@agent>").await;
    fixture.mention_in_new_thread("OTHER THREAD <@agent>").await;

    let session = super::load(&fixture.state, fixture.tenant_id, session_id)
        .await
        .expect("the session");
    let context = crate::tools::ToolContext {
        state: &fixture.state,
        session: &session,
        tenant_id: fixture.tenant_id,
        already_published: false,
        tool_output_chars: 20_000,
    };
    let call = ToolCall {
        id: "call_1".to_string(),
        name: tool_at(ToolLocation::Server),
        args: serde_json::json!({}),
    };
    match crate::tools::dispatch(&context, &call).await {
        crate::tools::Outcome::Result(result) => {
            assert!(!result.is_error, "{}", result.content);
            assert!(result.content.contains("FIRST THREAD"));
            assert!(
                !result.content.contains("OTHER THREAD"),
                "a tool only reads the thread of its session"
            );
        }
        crate::tools::Outcome::Waits(_) | crate::tools::Outcome::Published(_) => {
            panic!("the reader must answer")
        }
    }
}

#[tokio::test]
async fn a_session_that_never_stops_calling_tools_fails_on_the_turn_cap() {
    let forever: Vec<Vec<ChatToolCall>> = (0..20)
        .map(|turn| {
            vec![ChatToolCall {
                id: format!("call_{turn}"),
                name: "nonexistent".to_string(),
                arguments: "{}".to_string(),
            }]
        })
        .collect();
    let Some(fixture) = fixture(None, forever).await else {
        return;
    };
    let session_id = fixture.mention("loop forever <@agent>").await;

    let session = fixture
        .wait_for(session_id, &[SessionStatus::Done, SessionStatus::Failed])
        .await;
    assert_eq!(session.status, SessionStatus::Failed);
    assert_eq!(
        session.error_code.as_deref(),
        Some("session.too_many_steps")
    );
    assert!(session.transcript.validate().is_ok());
}

#[tokio::test]
async fn a_second_session_for_the_same_agent_and_thread_is_refused() {
    let Some(fixture) = fixture(None, Vec::new()).await else {
        return;
    };
    let session_id = fixture.mention("first <@agent>").await;
    let duplicate = sqlx::query!(
        r#"INSERT INTO agent_sessions (tenant_id, channel_id, thread_root_id, agent_id, kind, status)
           VALUES ($1, $2, $3, $4, 'agent', 'running')"#,
        fixture.tenant_id,
        fixture.channel_id,
        fixture.root_id,
        fixture.agent_id
    )
    .execute(&fixture.pool)
    .await;
    assert!(
        duplicate.is_err(),
        "the unique index must refuse a second session {session_id}"
    );
}

#[tokio::test]
async fn a_restart_fails_what_was_in_flight_and_keeps_what_waits_for_a_person() {
    let Some(fixture) = fixture(None, Vec::new()).await else {
        return;
    };
    let session_id = fixture.mention_without_start("hello <@agent>").await;
    let waiting_id = fixture
        .mention_in_new_thread_without_start("hello again <@agent>")
        .await;
    let unanswered = Transcript {
        version: shared::transcript::TRANSCRIPT_VERSION,
        entries: vec![
            Entry::User {
                id: Uuid::new_v4(),
                at: chrono::Utc::now(),
                text: "a question".to_string(),
            },
            Entry::Assistant {
                id: Uuid::new_v4(),
                at: chrono::Utc::now(),
                text: String::new(),
                calls: vec![ToolCall {
                    id: "call_1".to_string(),
                    name: waiting_tool(),
                    args: serde_json::json!({ "question": "which one?" }),
                }],
            },
        ],
    };
    sqlx::query!(
        r#"UPDATE agent_sessions SET status = 'running', transcript = $2 WHERE id = $1"#,
        session_id,
        serde_json::to_value(&unanswered).expect("a document")
    )
    .execute(&fixture.pool)
    .await
    .expect("a running session");
    sqlx::query!(
        r#"UPDATE agent_sessions SET status = 'waiting_user' WHERE id = $1"#,
        waiting_id
    )
    .execute(&fixture.pool)
    .await
    .expect("a waiting session");

    let reconciled = reconcile(&fixture.pool, Some(fixture.tenant_id))
        .await
        .expect("a reconciliation");
    assert!(reconciled >= 1);

    let failed = super::load(&fixture.state, fixture.tenant_id, session_id)
        .await
        .expect("the failed session");
    assert_eq!(failed.status, SessionStatus::Failed);
    assert_eq!(failed.error_code.as_deref(), Some("session.interrupted"));
    assert!(
        failed.transcript.validate().is_ok(),
        "the unanswered call was closed by an error result"
    );
    assert_eq!(
        failed.transcript.entries.last().map(Entry::role),
        Some("tool")
    );

    let waiting = super::load(&fixture.state, fixture.tenant_id, waiting_id)
        .await
        .expect("the waiting session");
    assert_eq!(waiting.status, SessionStatus::WaitingUser);
}

/// The lease columns of a session row, read straight from the database: the
/// engine state the public `Session` deliberately does not carry.
async fn lease_of(
    pool: &PgPool,
    session_id: Uuid,
) -> (
    Option<Uuid>,
    Option<Uuid>,
    Option<chrono::DateTime<chrono::Utc>>,
) {
    let row = sqlx::query!(
        r#"SELECT execution_id, lease_owner, lease_expires_at FROM agent_sessions WHERE id = $1"#,
        session_id
    )
    .fetch_one(pool)
    .await
    .expect("the session row");
    (row.execution_id, row.lease_owner, row.lease_expires_at)
}

/// Gives a session the lease of another worker, fresh or expired.
async fn lease_as(pool: &PgPool, session_id: Uuid, owner: Uuid, expired: bool) {
    sqlx::query!(
        r#"UPDATE agent_sessions
           SET lease_owner = $2,
               lease_expires_at = CASE
                   WHEN $3 THEN now() - interval '1 minute'
                   ELSE now() + interval '1 minute'
               END
           WHERE id = $1"#,
        session_id,
        owner,
        expired
    )
    .execute(pool)
    .await
    .expect("a lease");
}

#[tokio::test]
async fn an_idle_claim_mints_a_new_execution_and_takes_the_lease() {
    let Some(fixture) = fixture(None, Vec::new()).await else {
        return;
    };
    let session_id = fixture.mention("first <@agent>").await;
    fixture.wait_for(session_id, &[SessionStatus::Done]).await;
    let (first_execution, _, _) = lease_of(&fixture.pool, session_id).await;
    let first_execution = first_execution.expect("the finished execution left its id");

    let claimed = super::claim(&fixture.state, fixture.tenant_id, session_id)
        .await
        .expect("a claim")
        .expect("an idle session is claimable");
    assert_eq!(claimed.status, SessionStatus::Running);
    let minted = claimed.execution_id.expect("a claim mints an execution id");
    assert_ne!(
        minted, first_execution,
        "an idle claim starts a new execution, not a relay of the old one"
    );
    let (execution_id, owner, expires) = lease_of(&fixture.pool, session_id).await;
    assert_eq!(execution_id, Some(minted));
    assert_eq!(
        owner,
        Some(fixture.state.lease.owner),
        "the claim takes the lease of this process"
    );
    assert!(
        expires.expect("a claim sets the deadline") > chrono::Utc::now(),
        "the claimed lease is fresh"
    );
}

#[tokio::test]
async fn a_running_session_with_an_expired_lease_is_handed_over_keeping_its_execution() {
    let Some(fixture) = fixture(None, Vec::new()).await else {
        return;
    };
    let session_id = fixture.mention_without_start("hello <@agent>").await;
    let (execution_id, _, _) = lease_of(&fixture.pool, session_id).await;
    let execution_id = execution_id.expect("the waking transaction mints an execution id");
    lease_as(&fixture.pool, session_id, Uuid::new_v4(), true).await;

    let claimed = super::claim(&fixture.state, fixture.tenant_id, session_id)
        .await
        .expect("a claim")
        .expect("an expired lease is handable over");
    assert_eq!(
        claimed.execution_id,
        Some(execution_id),
        "the handover relays the same execution, it is not a new one"
    );
    let (_, owner, expires) = lease_of(&fixture.pool, session_id).await;
    assert_eq!(
        owner,
        Some(fixture.state.lease.owner),
        "the claim takes over the lease"
    );
    assert!(
        expires.expect("a deadline") > chrono::Utc::now(),
        "the taken-over lease is fresh"
    );
}

#[tokio::test]
async fn a_running_session_with_a_fresh_lease_refuses_the_claim() {
    let Some(fixture) = fixture(None, Vec::new()).await else {
        return;
    };
    let session_id = fixture.mention_without_start("hello <@agent>").await;
    let other_worker = Uuid::new_v4();
    lease_as(&fixture.pool, session_id, other_worker, false).await;

    let claimed = super::claim(&fixture.state, fixture.tenant_id, session_id)
        .await
        .expect("a claim");
    assert!(
        claimed.is_none(),
        "a fresh lease means another worker owns the session"
    );
    let (_, owner, _) = lease_of(&fixture.pool, session_id).await;
    assert_eq!(
        owner,
        Some(other_worker),
        "the refused claim changed nothing"
    );
}

#[tokio::test]
async fn a_finish_carrying_a_stale_execution_id_does_not_touch_the_row() {
    let Some(fixture) = fixture(None, Vec::new()).await else {
        return;
    };
    let session_id = fixture.mention_without_start("hello <@agent>").await;
    let (execution_id, _, _) = lease_of(&fixture.pool, session_id).await;
    let execution_id = execution_id.expect("an execution id");

    let stale = super::finish(
        &fixture.state,
        fixture.tenant_id,
        session_id,
        Uuid::new_v4(),
        SessionStatus::Done,
        None,
    )
    .await
    .expect("a finish");
    assert!(stale.is_none(), "a stale execution id is fenced out");
    let row = sqlx::query!(
        r#"SELECT status AS "status: SessionStatus", execution_id FROM agent_sessions WHERE id = $1"#,
        session_id
    )
    .fetch_one(&fixture.pool)
    .await
    .expect("the session row");
    assert_eq!(row.status, SessionStatus::Running, "the row is untouched");
    assert_eq!(row.execution_id, Some(execution_id));

    let own = super::finish(
        &fixture.state,
        fixture.tenant_id,
        session_id,
        execution_id,
        SessionStatus::Done,
        None,
    )
    .await
    .expect("a finish")
    .expect("the execution's own finish lands");
    assert_eq!(own.status, SessionStatus::Done);
}

#[tokio::test]
async fn the_heartbeat_renews_the_lease_for_the_whole_execution() {
    let gate = Arc::new(Notify::new());
    let lease = super::Lease {
        owner: Uuid::new_v4(),
        ttl: chrono::Duration::seconds(30),
        heartbeat: chrono::Duration::milliseconds(100),
    };
    let Some(fixture) = fixture_with_lease(Some(gate.clone()), Vec::new(), lease).await else {
        return;
    };
    let session_id = fixture.mention("hello <@agent>").await;

    let deadline = tokio::time::Instant::now() + WAIT;
    while fixture.calls.load(Ordering::SeqCst) == 0 {
        assert!(tokio::time::Instant::now() < deadline, "no call in flight");
        tokio::time::sleep(POLL).await;
    }
    let (_, owner, first) = lease_of(&fixture.pool, session_id).await;
    assert_eq!(
        owner,
        Some(lease.owner),
        "the dispatcher adopted the lease of this process"
    );
    let first = first.expect("the adoption set a deadline");

    tokio::time::sleep(Duration::from_millis(350)).await;
    let (_, _, second) = lease_of(&fixture.pool, session_id).await;
    assert!(
        second.expect("a deadline") > first,
        "the heartbeat renewed the lease while the provider call was still open"
    );

    gate.notify_one();
    let session = fixture
        .wait_for(session_id, &[SessionStatus::Done, SessionStatus::Failed])
        .await;
    assert_eq!(session.status, SessionStatus::Done);
}

#[tokio::test]
async fn the_reconciliation_fails_every_running_session_regardless_of_its_lease() {
    let Some(fixture) = fixture(None, Vec::new()).await else {
        return;
    };
    let fresh_id = fixture.mention_without_start("hello <@agent>").await;
    let expired_id = fixture
        .mention_in_new_thread_without_start("hello again <@agent>")
        .await;
    let bare_id = fixture
        .mention_in_new_thread_without_start("hello once more <@agent>")
        .await;
    let other_worker = Uuid::new_v4();
    lease_as(&fixture.pool, fresh_id, other_worker, false).await;
    lease_as(&fixture.pool, expired_id, other_worker, true).await;

    let reconciled = reconcile(&fixture.pool, Some(fixture.tenant_id))
        .await
        .expect("a reconciliation");
    assert_eq!(
        reconciled, 3,
        "at N=1 every running session is swept, whatever its lease"
    );

    for (session_id, lease) in [
        (fresh_id, "a fresh lease"),
        (expired_id, "an expired lease"),
        (bare_id, "no lease at all"),
    ] {
        let session = super::load(&fixture.state, fixture.tenant_id, session_id)
            .await
            .expect("the swept session");
        assert_eq!(
            session.status,
            SessionStatus::Failed,
            "a running session with {lease} is failed at boot: no executor holds it at N=1"
        );
        assert_eq!(session.error_code.as_deref(), Some("session.interrupted"));
    }
}

#[tokio::test]
async fn a_stopped_session_keeps_what_it_was_waiting_for_closed() {
    let Some(fixture) = fixture(None, Vec::new()).await else {
        return;
    };
    let session_id = fixture.mention("hello <@agent>").await;
    let unanswered = Transcript {
        version: shared::transcript::TRANSCRIPT_VERSION,
        entries: vec![Entry::Assistant {
            id: Uuid::new_v4(),
            at: chrono::Utc::now(),
            text: String::new(),
            calls: vec![ToolCall {
                id: "call_1".to_string(),
                name: waiting_tool(),
                args: serde_json::json!({ "question": "which one?" }),
            }],
        }],
    };
    sqlx::query!(
        r#"UPDATE agent_sessions SET status = 'waiting_user', transcript = $2 WHERE id = $1"#,
        session_id,
        serde_json::to_value(&unanswered).expect("a document")
    )
    .execute(&fixture.pool)
    .await
    .expect("a waiting session");

    let stopped = super::stop(&fixture.state, fixture.tenant_id, session_id)
        .await
        .expect("a stop");
    assert_eq!(stopped.status, SessionStatus::Cancelled);
    assert!(stopped.transcript.validate().is_ok());
    assert_eq!(
        stopped.transcript.entries.last().map(Entry::role),
        Some("tool")
    );
    let delta = WsEvent::SessionUpdated {
        channel_id: fixture.channel_id,
        session: stopped,
    };
    assert_eq!(
        serde_json::to_value(delta).expect("a frame")["type"],
        "session_updated"
    );
}

/// A second agent for mention tests, member of the fixture channel or not.
async fn add_agent(fixture: &Fixture, agent_id: Uuid, member: bool) {
    sqlx::query!(
        r#"INSERT INTO agents (tenant_id, id, name, mission, status) VALUES ($1, $2, 'Helper', '', 'active')"#,
        fixture.tenant_id,
        agent_id
    )
    .execute(&fixture.pool)
    .await
    .expect("an agent");
    if member {
        sqlx::query!(
            r#"INSERT INTO channel_members (tenant_id, channel_id, agent_id) VALUES ($1, $2, $3)"#,
            fixture.tenant_id,
            fixture.channel_id,
            agent_id
        )
        .execute(&fixture.pool)
        .await
        .expect("a membership");
    }
}

/// The session of an agent in the fixture thread, if a mention opened one.
async fn session_of(fixture: &Fixture, agent_id: Uuid) -> Option<Uuid> {
    sqlx::query_scalar!(
        r#"SELECT id FROM agent_sessions
           WHERE tenant_id = $1 AND thread_root_id = $2 AND agent_id = $3 AND archived_at IS NULL"#,
        fixture.tenant_id,
        fixture.root_id,
        agent_id
    )
    .fetch_optional(&fixture.pool)
    .await
    .expect("a query")
}

/// Upserts a workspace-level settings row directly, as the seeded default
/// would be stored. An upsert, so a concurrent backfill test seeding the same
/// key cannot make this insert fail.
async fn set_workspace_setting(fixture: &Fixture, key: &str, value: i64) {
    sqlx::query!(
        r#"INSERT INTO settings (tenant_id, key, value) VALUES ($1, $2, $3)
           ON CONFLICT (tenant_id, channel_id, agent_id, workflow_id, step_key, key)
           DO UPDATE SET value = EXCLUDED.value"#,
        fixture.tenant_id,
        key,
        serde_json::Value::from(value)
    )
    .execute(&fixture.pool)
    .await
    .expect("a settings row");
}

#[tokio::test]
async fn a_publish_mention_wakes_a_member_agent() {
    let other = Uuid::new_v4();
    let Some(fixture) = fixture(
        None,
        vec![vec![publish_call("call_1", &format!("hello <@{other}>"))]],
    )
    .await
    else {
        return;
    };
    add_agent(&fixture, other, true).await;

    let session_id = fixture.mention("which service is down? <@agent>").await;
    fixture.wait_for(session_id, &[SessionStatus::Done]).await;

    assert!(
        session_of(&fixture, other).await.is_some(),
        "a mention in a published message wakes a member agent"
    );
}

#[tokio::test]
async fn a_publish_mention_does_not_wake_a_non_member() {
    let other = Uuid::new_v4();
    let Some(fixture) = fixture(
        None,
        vec![vec![publish_call("call_1", &format!("hello <@{other}>"))]],
    )
    .await
    else {
        return;
    };
    add_agent(&fixture, other, false).await;

    let session_id = fixture.mention("which service is down? <@agent>").await;
    fixture.wait_for(session_id, &[SessionStatus::Done]).await;

    assert!(
        session_of(&fixture, other).await.is_none(),
        "a mention must not wake an agent that is not a member of the channel"
    );
}

#[tokio::test]
async fn a_publish_mention_wakes_at_most_three_agents() {
    let others: Vec<Uuid> = (0..4).map(|_| Uuid::new_v4()).collect();
    let body = others
        .iter()
        .map(|id| format!("<@{id}>"))
        .collect::<Vec<_>>()
        .join(" ");
    let Some(fixture) = fixture(None, vec![vec![publish_call("call_1", &body)]]).await else {
        return;
    };
    for id in &others {
        add_agent(&fixture, *id, true).await;
    }

    let session_id = fixture.mention("which service is down? <@agent>").await;
    fixture.wait_for(session_id, &[SessionStatus::Done]).await;

    for (index, id) in others.iter().enumerate() {
        assert_eq!(
            session_of(&fixture, *id).await.is_some(),
            index < 3,
            "agent {index} wake state: only the first three mentions wake"
        );
    }
}

#[tokio::test]
async fn a_publish_mention_wakes_as_many_agents_as_the_setting_allows() {
    let others: Vec<Uuid> = (0..3).map(|_| Uuid::new_v4()).collect();
    let body = others
        .iter()
        .map(|id| format!("<@{id}>"))
        .collect::<Vec<_>>()
        .join(" ");
    let Some(fixture) = fixture(None, vec![vec![publish_call("call_1", &body)]]).await else {
        return;
    };
    for id in &others {
        add_agent(&fixture, *id, true).await;
    }
    set_workspace_setting(&fixture, "limits.max_agent_mentions", 2).await;

    let session_id = fixture.mention("which service is down? <@agent>").await;
    fixture.wait_for(session_id, &[SessionStatus::Done]).await;

    for (index, id) in others.iter().enumerate() {
        assert_eq!(
            session_of(&fixture, *id).await.is_some(),
            index < 2,
            "agent {index}: the settings cap of two wins over the historical three"
        );
    }
}

/// A channel row of the fixture workspace.
async fn add_channel(
    fixture: &Fixture,
    id: Uuid,
    kind: &str,
    parent_id: Option<Uuid>,
    name: &str,
    private: bool,
) {
    sqlx::query!(
        r#"INSERT INTO channels (tenant_id, id, kind, parent_id, name, is_private)
           VALUES ($1, $2, $3, $4, $5, $6)"#,
        fixture.tenant_id,
        id,
        kind,
        parent_id,
        name,
        private
    )
    .execute(&fixture.pool)
    .await
    .expect("a channel");
}

/// Makes an agent a direct member of a channel.
async fn join_channel_as_agent(fixture: &Fixture, channel_id: Uuid, agent_id: Uuid) {
    sqlx::query!(
        r#"INSERT INTO channel_members (tenant_id, channel_id, agent_id) VALUES ($1, $2, $3)"#,
        fixture.tenant_id,
        channel_id,
        agent_id
    )
    .execute(&fixture.pool)
    .await
    .expect("a membership");
}

/// Makes a person a direct member of a channel.
async fn join_channel_as_account(fixture: &Fixture, channel_id: Uuid, account_id: Uuid) {
    sqlx::query!(
        r#"INSERT INTO channel_members (tenant_id, channel_id, account_id) VALUES ($1, $2, $3)"#,
        fixture.tenant_id,
        channel_id,
        account_id
    )
    .execute(&fixture.pool)
    .await
    .expect("a membership");
}

/// A session row in the fixture thread, loaded, without running its execution.
async fn loaded_session(fixture: &Fixture) -> Session {
    let session_id = fixture.mention_without_start("hello <@agent>").await;
    super::load(&fixture.state, fixture.tenant_id, session_id)
        .await
        .expect("the session")
}

/// Runs one tool call in the session's own context and returns what the model
/// would read, so a test asserts on the tool result, not on the engine. The cap
/// is the historical default: the settings-driven cap is tested end to end.
async fn run_tool(
    fixture: &Fixture,
    session: &Session,
    name: &str,
    args: serde_json::Value,
) -> ToolResult {
    let context = crate::tools::ToolContext {
        state: &fixture.state,
        session,
        tenant_id: fixture.tenant_id,
        already_published: false,
        tool_output_chars: 20_000,
    };
    let call = ToolCall {
        id: "call_1".to_string(),
        name: name.to_string(),
        args,
    };
    match crate::tools::dispatch(&context, &call).await {
        crate::tools::Outcome::Result(result) => result,
        crate::tools::Outcome::Waits(_) | crate::tools::Outcome::Published(_) => {
            panic!("a read tool must answer")
        }
    }
}

#[tokio::test]
async fn the_channel_listing_shows_only_where_the_agent_is_a_member() {
    let Some(fixture) = fixture(None, Vec::new()).await else {
        return;
    };
    let session = loaded_session(&fixture).await;

    let empty = run_tool(
        &fixture,
        &session,
        crate::tools::LIST_CHANNELS_TOOL,
        serde_json::json!({}),
    )
    .await;
    assert!(!empty.is_error, "{}", empty.content);
    assert!(
        empty.content.contains("not a member of any channel"),
        "{}",
        empty.content
    );

    let category = Uuid::new_v4();
    let public_child = Uuid::new_v4();
    let private_child = Uuid::new_v4();
    let unrelated = Uuid::new_v4();
    add_channel(&fixture, category, "category", None, "ops", false).await;
    add_channel(
        &fixture,
        public_child,
        "channel",
        Some(category),
        "public-child",
        false,
    )
    .await;
    add_channel(
        &fixture,
        private_child,
        "channel",
        Some(category),
        "private-child",
        true,
    )
    .await;
    add_channel(&fixture, unrelated, "channel", None, "elsewhere", false).await;
    join_channel_as_agent(&fixture, fixture.channel_id, fixture.agent_id).await;
    join_channel_as_agent(&fixture, category, fixture.agent_id).await;

    let listed = run_tool(
        &fixture,
        &session,
        crate::tools::LIST_CHANNELS_TOOL,
        serde_json::json!({}),
    )
    .await;
    assert!(!listed.is_error, "{}", listed.content);
    for id in [category, fixture.channel_id, public_child] {
        assert!(
            listed.content.contains(&id.to_string()),
            "missing {id}: {}",
            listed.content
        );
    }
    for id in [private_child, unrelated] {
        assert!(
            !listed.content.contains(&id.to_string()),
            "unexpected {id}: {}",
            listed.content
        );
    }
    assert!(
        listed.content.contains("3 channel(s):"),
        "{}",
        listed.content
    );
}

#[tokio::test]
async fn the_tool_output_cap_comes_from_the_settings() {
    let call = ChatToolCall {
        id: "call_1".to_string(),
        name: crate::tools::LIST_CHANNELS_TOOL.to_string(),
        arguments: "{}".to_string(),
    };
    let Some(fixture) = fixture(None, vec![vec![call]]).await else {
        return;
    };
    join_channel_as_agent(&fixture, fixture.channel_id, fixture.agent_id).await;
    set_workspace_setting(&fixture, "limits.tool_output_chars", 10).await;

    let session_id = fixture.mention("hello <@agent>").await;
    let session = fixture
        .wait_for(session_id, &[SessionStatus::Done, SessionStatus::Failed])
        .await;
    assert_eq!(session.status, SessionStatus::Done);

    let full = run_tool(
        &fixture,
        &session,
        crate::tools::LIST_CHANNELS_TOOL,
        serde_json::json!({}),
    )
    .await;
    assert!(!full.is_error, "{}", full.content);
    assert!(
        full.content.chars().count() > 10,
        "the fixture output exceeds the cap: {}",
        full.content
    );

    let capped = session
        .transcript
        .entries
        .iter()
        .find_map(|entry| match entry {
            Entry::Tool { content, .. } => Some(content.clone()),
            _ => None,
        })
        .expect("a tool result in the transcript");
    assert_eq!(
        capped,
        shared::tool::truncate_middle(&full.content, 10),
        "the execution truncated the tool output at the cap the settings set"
    );
}

#[tokio::test]
async fn the_member_listing_gives_mentions_and_never_a_name() {
    let other = Uuid::new_v4();
    let Some(fixture) = fixture(None, Vec::new()).await else {
        return;
    };
    add_agent(&fixture, other, true).await;
    join_channel_as_account(&fixture, fixture.channel_id, fixture.account_id).await;
    join_channel_as_agent(&fixture, fixture.channel_id, fixture.agent_id).await;
    let session = loaded_session(&fixture).await;

    let listed = run_tool(
        &fixture,
        &session,
        crate::tools::LIST_MEMBERS_TOOL,
        serde_json::json!({}),
    )
    .await;
    assert!(!listed.is_error, "{}", listed.content);
    assert!(
        listed
            .content
            .contains(&format!("user <@{}>", fixture.account_id)),
        "{}",
        listed.content
    );
    assert!(
        listed
            .content
            .contains(&format!("agent <@{}>", fixture.agent_id)),
        "{}",
        listed.content
    );
    assert!(
        listed.content.contains(&format!("agent <@{other}>")),
        "{}",
        listed.content
    );
    assert!(
        listed.content.contains("3 member(s):"),
        "{}",
        listed.content
    );
    assert!(
        !listed.content.contains("Tester"),
        "a name must never reach the provider: {}",
        listed.content
    );
    assert!(
        !listed.content.contains("@test.dev"),
        "an email must never reach the provider: {}",
        listed.content
    );

    let refused = run_tool(
        &fixture,
        &session,
        crate::tools::LIST_MEMBERS_TOOL,
        serde_json::json!({ "channel_id": fixture.channel_id }),
    )
    .await;
    assert!(
        refused.is_error,
        "an argument this tool does not take must be refused"
    );
}

#[tokio::test]
async fn the_thread_listing_reads_a_member_channel_and_refuses_the_others() {
    let Some(fixture) = fixture(None, Vec::new()).await else {
        return;
    };
    let unrelated = Uuid::new_v4();
    add_channel(&fixture, unrelated, "channel", None, "elsewhere", false).await;
    join_channel_as_agent(&fixture, fixture.channel_id, fixture.agent_id).await;
    let session = loaded_session(&fixture).await;

    let listed = run_tool(
        &fixture,
        &session,
        crate::tools::LIST_THREADS_TOOL,
        serde_json::json!({ "channel_id": fixture.channel_id.to_string() }),
    )
    .await;
    assert!(!listed.is_error, "{}", listed.content);
    assert!(
        listed.content.contains("1 thread(s):"),
        "{}",
        listed.content
    );
    assert!(
        listed.content.contains(&fixture.root_id.to_string()),
        "{}",
        listed.content
    );
    assert!(
        listed.content.contains("which service is down?"),
        "{}",
        listed.content
    );
    assert!(
        listed
            .content
            .contains(&format!("from user <@{}>", fixture.account_id)),
        "{}",
        listed.content
    );
    assert!(listed.content.contains("(1 replies)"), "{}", listed.content);

    let refused = run_tool(
        &fixture,
        &session,
        crate::tools::LIST_THREADS_TOOL,
        serde_json::json!({ "channel_id": unrelated.to_string() }),
    )
    .await;
    assert!(
        refused.is_error,
        "a channel the agent is not a member of must be refused"
    );
    assert!(
        refused.content.contains("not a member"),
        "{}",
        refused.content
    );
}
