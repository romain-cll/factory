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

use futures_util::stream::{self, Stream};

use shared::crypto::{self, MasterKey};
use shared::error::{AppError, AppResult, ErrorCode};
use shared::model::{ChatEvent, ChatMessage, ChatRequest, ChatResponse, ChatToolCall};
use shared::tool::{ToolLocation, ToolResult};
use shared::transcript::{Entry, ToolCall, Transcript};
use shared::types::{Session, SessionStatus, WsEvent};

use super::{enqueue_mention, enqueue_wake, reconcile, remove_input};
use crate::auth::LogSender;
use crate::models::{Capability, Gateway, HttpClient, ModelProvider};
use crate::routes::AppState;
use crate::ws::WsHub;

const WAIT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(20);

/// A provider that answers instantly, or waits on a gate so the test can send
/// more inputs while a turn is in flight. `fail_fast` counts the leading calls
/// that fail before any token (the fallback model may retry those), and
/// `fail_mid_stream` counts the calls whose stream drops after one delta (it
/// may not).
struct FakeProvider {
    calls: Arc<AtomicUsize>,
    requests: Arc<Mutex<Vec<Vec<ChatMessage>>>>,
    gate: Option<Arc<Notify>>,
    script: Arc<Mutex<VecDeque<Vec<ChatToolCall>>>>,
    fail_fast: Arc<AtomicUsize>,
    fail_mid_stream: Arc<AtomicUsize>,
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
        &["fake-1", "fake-2"]
    }

    fn chat<'a>(
        &'a self,
        _http: &'a HttpClient,
        _api_key: &'a str,
        req: ChatRequest,
    ) -> Pin<Box<dyn Future<Output = AppResult<ChatResponse>> + Send + 'a>> {
        Box::pin(async move {
            let index = self.calls.fetch_add(1, Ordering::SeqCst);
            if self.fail_fast.load(Ordering::SeqCst) > 0 {
                self.fail_fast.fetch_sub(1, Ordering::SeqCst);
                return Err(AppError::coded(
                    ErrorCode::ProviderCallFailed,
                    502,
                    "fake provider down",
                ));
            }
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

    fn chat_stream(
        self: Arc<Self>,
        http: HttpClient,
        api_key: String,
        req: ChatRequest,
    ) -> Pin<Box<dyn Stream<Item = AppResult<ChatEvent>> + Send + 'static>> {
        if self.fail_mid_stream.load(Ordering::SeqCst) > 0 {
            self.fail_mid_stream.fetch_sub(1, Ordering::SeqCst);
            self.calls.fetch_add(1, Ordering::SeqCst);
            return Box::pin(stream::iter(vec![
                Ok(ChatEvent::Delta {
                    content: "partial".to_string(),
                }),
                Err(AppError::coded(
                    ErrorCode::ProviderCallFailed,
                    502,
                    "fake provider dropped the stream",
                )),
            ]));
        }
        let turn = async move { self.chat(&http, &api_key, req).await };
        crate::models::one_chunk_stream(Box::pin(turn))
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
    fail_fast: Arc<AtomicUsize>,
    fail_mid_stream: Arc<AtomicUsize>,
    worker: Option<tokio::task::JoinHandle<()>>,
    listeners: Vec<tokio::task::JoinHandle<()>>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            worker.abort();
        }
        for listener in self.listeners.drain(..) {
            listener.abort();
        }
    }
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
    let secret_id = sqlx::query_scalar!(
        r#"INSERT INTO secrets (tenant_id, name, ciphertext, key_version, provider)
           VALUES ($1, 'fake', $2, 1, 'fake')
           RETURNING id"#,
        tenant_id,
        ciphertext
    )
    .fetch_one(pool)
    .await
    .expect("a fixture row");
    sqlx::query!(
        r#"INSERT INTO settings (tenant_id, key, value, agent_id)
           VALUES ($1, 'agent.key', to_jsonb($2::text), $3)"#,
        tenant_id,
        secret_id.to_string(),
        agent_id
    )
    .execute(pool)
    .await
    .expect("a fixture row");
    sqlx::query!(
        r#"INSERT INTO settings (tenant_id, key, value, agent_id)
           VALUES ($1, 'agent.model', to_jsonb('fake-1'::text), $2)"#,
        tenant_id,
        agent_id
    )
    .execute(pool)
    .await
    .expect("a fixture row");
}

/// The lease a test process holds unless a test overrides it: a per-test owner
/// id, so two fixtures never share one, and the D5/D6 default timings.
fn test_lease() -> super::Lease {
    super::Lease {
        owner: Uuid::new_v4(),
        ttl: chrono::Duration::seconds(30),
        heartbeat: chrono::Duration::seconds(5),
        max_replays: 3,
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
    build_fixture(gate, script, lease, None).await
}

/// The fixture with the worker role running, for the tests that exercise the
/// queue end to end: the wake jobs are dequeued, claimed and executed by the
/// loop, exactly like the solo deployment.
async fn fixture_with_worker(
    gate: Option<Arc<Notify>>,
    script: Vec<Vec<ChatToolCall>>,
    config: crate::worker::WorkerConfig,
) -> Option<Fixture> {
    build_fixture(gate, script, test_lease(), Some(config)).await
}

/// The worker timings of a test: a fast poll so a wake is dequeued quickly, and
/// a visibility timeout far above any test execution so a job is never
/// redelivered mid-test unless the test asks for it.
fn test_worker_config() -> crate::worker::WorkerConfig {
    crate::worker::WorkerConfig {
        visibility_timeout: Duration::from_secs(60),
        visibility_heartbeat: Duration::from_secs(5),
        poll: Duration::from_millis(20),
    }
}

async fn build_fixture(
    gate: Option<Arc<Notify>>,
    script: Vec<Vec<ChatToolCall>>,
    lease: super::Lease,
    worker_config: Option<crate::worker::WorkerConfig>,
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
    let fail_fast = Arc::new(AtomicUsize::new(0));
    let fail_mid_stream = Arc::new(AtomicUsize::new(0));
    let gateway = Gateway::with_providers(vec![Arc::new(FakeProvider {
        calls: calls.clone(),
        requests: requests.clone(),
        gate,
        script: Arc::new(Mutex::new(script.into())),
        fail_fast: fail_fast.clone(),
        fail_mid_stream: fail_mid_stream.clone(),
    })]);
    let queue = format!("wake_t_{}", &Uuid::new_v4().simple().to_string()[..12]);
    crate::queue::ensure_pgmq(&pool, &queue)
        .await
        .expect("the pgmq queue");
    let state = AppState {
        pool: pool.clone(),
        email_sender: Arc::new(LogSender),
        access_secret: "test-secret".to_string(),
        hash_pepper: "test-pepper".to_string(),
        master_key,
        gateway,
        ws_hub: WsHub::default(),
        aborts: super::Aborts::default(),
        lease,
        queue,
    };
    let worker = worker_config.map(|config| {
        let worker_state = state.clone();
        tokio::spawn(async move {
            let _ = crate::worker::run(worker_state, config).await;
        })
    });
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
        fail_fast,
        fail_mid_stream,
        worker,
        listeners: Vec::new(),
    })
}

impl Fixture {
    /// Inserts one message and arms the mention inside one transaction, the way
    /// `messages::post` does: the input queued, the row armed (`running`, fresh
    /// execution id, no lease) and the wake job enqueued, all before the commit.
    /// Returns the message and the armed session, if the mention armed one.
    async fn arm(
        &self,
        thread_root_id: Option<Uuid>,
        body: &str,
    ) -> (shared::types::Message, Option<Uuid>) {
        let mut tx = self.pool.begin().await.expect("a transaction");
        let message = sqlx::query_as!(
            shared::types::Message,
            r#"INSERT INTO messages (tenant_id, channel_id, thread_root_id, actor_account_id, kind, body)
               VALUES ($1, $2, $3, $4, 'text', $5)
               RETURNING id, tenant_id, channel_id, thread_root_id, session_id, actor_account_id,
                         actor_agent_id, kind, body, payload, external_origin, created_at"#,
            self.tenant_id,
            self.channel_id,
            thread_root_id,
            self.account_id,
            body
        )
        .fetch_one(&mut *tx)
        .await
        .expect("a message");
        let opened = enqueue_mention(&mut tx, self.tenant_id, self.agent_id, &message)
            .await
            .expect("a queue entry");
        if let Some(session_id) = opened {
            enqueue_wake(&mut tx, &self.state.queue, self.tenant_id, session_id)
                .await
                .expect("a wake job");
        }
        tx.commit().await.expect("a commit");
        (message, opened)
    }

    /// Adopts an armed session and runs its execution: the steps the worker
    /// takes after dequeuing the wake job. The tests that do not run a worker
    /// loop drive the same steps directly.
    async fn adopt_and_run(&self, session_id: Uuid) {
        let row = match super::claim(&self.state, self.tenant_id, session_id)
            .await
            .expect("a claim")
        {
            super::ClaimOutcome::Claimed(row) => row,
            super::ClaimOutcome::Refused => panic!("an armed session is claimable, got a refusal"),
            super::ClaimOutcome::Poisoned(_) => {
                panic!("an armed session is claimable, got a poison")
            }
        };
        let execution_id = row
            .execution_id
            .expect("a claimed session carries an execution id");
        let session = Session::from(row);
        crate::worker::announce_started(&self.state, &session)
            .await
            .expect("the started event");
        let state = self.state.clone();
        let tenant_id = self.tenant_id;
        tokio::spawn(async move {
            super::execute_session(state, tenant_id, session_id, execution_id).await;
        });
    }

    /// Opens a session without starting its execution: the shape a restart finds,
    /// where the row says `running`, nobody holds the lease yet and the wake job
    /// waits in the queue.
    async fn mention_without_start(&self, body: &str) -> Uuid {
        let (_, opened) = self.arm(Some(self.root_id), body).await;
        self.session_id(opened, self.root_id).await
    }

    async fn mention_in_new_thread_without_start(&self, body: &str) -> Uuid {
        let (message, opened) = self.arm(None, body).await;
        self.session_id(opened, message.id).await
    }

    /// Posts a root message in the channel and mentions the agent there, which
    /// opens a session in a new thread, then adopts it and runs the execution.
    async fn mention_in_new_thread(&self, body: &str) -> Uuid {
        let (message, opened) = self.arm(None, body).await;
        let session_id = self.session_id(opened, message.id).await;
        self.adopt_and_run(session_id).await;
        session_id
    }

    /// Posts a message in the thread that mentions the agent, in one transaction,
    /// then adopts the session and runs its execution.
    async fn mention(&self, body: &str) -> Uuid {
        let (_, opened) = self.arm(Some(self.root_id), body).await;
        let session_id = self.session_id(opened, self.root_id).await;
        if opened.is_some() {
            self.adopt_and_run(session_id).await;
        }
        session_id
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

    /// Mentions the agent in the thread, then announces the message like the
    /// posting path does once its transaction is committed, and adopts the
    /// armed session the way the worker would after dequeuing the job.
    async fn mention_announced(&self, body: &str) -> Uuid {
        let (message, opened) = self.arm(Some(self.root_id), body).await;
        let session_id = self.session_id(opened, self.root_id).await;
        crate::messages::announce(&self.state, &crate::messages::Posted { message }).await;
        if opened.is_some() {
            self.adopt_and_run(session_id).await;
        }
        session_id
    }

    /// A second `AppState` over the same database and queue: the other process
    /// of a split deployment — its own rooms, its own abort registry, its own
    /// lease owner — the way `FACTORY_ROLE` splits one deployment across
    /// processes (D2, D8).
    fn second_state(&self) -> AppState {
        AppState {
            pool: self.pool.clone(),
            email_sender: Arc::new(LogSender),
            access_secret: "test-secret".to_string(),
            hash_pepper: "test-pepper".to_string(),
            master_key: self.state.master_key.clone(),
            gateway: self.state.gateway.clone(),
            ws_hub: WsHub::default(),
            aborts: super::Aborts::default(),
            lease: test_lease(),
            queue: self.state.queue.clone(),
        }
    }

    /// Spins the worker role's stop listener on this fixture's state, like
    /// `main` does for a process running the worker role, and waits until it
    /// LISTENs: delivery is at most once, so a test must never NOTIFY into a
    /// listener that is not ready yet.
    async fn listen_stops(&mut self) {
        let (ready, wait) = tokio::sync::oneshot::channel();
        let state = self.state.clone();
        self.listeners.push(tokio::spawn(async move {
            crate::notify::listen_stops_ready(state, ready).await;
        }));
        wait.await.expect("the stop listener is listening");
    }

    /// Spins the api role's WS fan-out listener on a state, like `main` does
    /// for a process serving the api role, and waits until it LISTENs.
    async fn listen_ws(&mut self, state: AppState) {
        let (ready, wait) = tokio::sync::oneshot::channel();
        self.listeners.push(tokio::spawn(async move {
            crate::notify::listen_ws_ready(state, ready).await;
        }));
        wait.await.expect("the ws listener is listening");
    }

    /// Starts a worker loop on this fixture's state that runs until the test
    /// ends, for the tests that drive the queue end to end but set the scene
    /// before any worker may dequeue.
    fn start_worker(&mut self, config: crate::worker::WorkerConfig) {
        let state = self.state.clone();
        self.listeners.push(tokio::spawn(async move {
            let _ = crate::worker::run_until(state, config, std::future::pending::<()>()).await;
        }));
    }

    /// Waits until a provider call is in flight.
    async fn wait_for_calls(&self, count: usize) {
        let deadline = tokio::time::Instant::now() + WAIT;
        while self.calls.load(Ordering::SeqCst) < count {
            assert!(
                tokio::time::Instant::now() < deadline,
                "no provider call in flight"
            );
            tokio::time::sleep(POLL).await;
        }
    }

    /// Waits until the wake job of a session is gone from the queue: the worker
    /// deletes it when the execution ends, just after the status write that
    /// closes the session — so a test observes the end of an execution by
    /// waiting for the delete, never by asserting it immediately.
    async fn wait_for_job_gone(&self, session_id: Uuid) {
        let deadline = tokio::time::Instant::now() + WAIT;
        loop {
            if crate::queue::queue_rows(&self.pool, &self.state.queue, session_id)
                .await
                .is_empty()
            {
                return;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "the wake job of {session_id} is still queued"
            );
            tokio::time::sleep(POLL).await;
        }
    }
}

/// The next frame of a room, within the test wait.
async fn next_frame(room: &mut tokio::sync::broadcast::Receiver<String>) -> String {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        match tokio::time::timeout_at(deadline, room.recv()).await {
            Ok(Ok(frame)) => return frame,
            Ok(Err(tokio::sync::broadcast::error::RecvError::Lagged(_))) => {}
            _ => panic!("no frame on the room within {WAIT:?}"),
        }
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
        vec!["user", "marker", "assistant", "tool", "assistant"],
        "the publish turn writes its marker before the turn is recorded, then the turn that ends the execution without a reminder"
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

/// Shadow mode (roadmap step 2) ended with step 4: the wake is enqueued to the
/// durable queue inside the message transaction, and the worker role dequeues
/// it. The queue behavior is tested end to end by the worker tests below.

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

    let events = fixture.wait_for_events(session_id, 2).await;
    let types: Vec<&str> = events
        .iter()
        .map(|(event_type, _, _)| event_type.as_str())
        .collect();
    assert_eq!(
        types,
        vec!["queued", "finished"],
        "the wake was queued in the arming transaction, and no execution ever started, so only the close follows"
    );
    assert_eq!(events[1].0, "finished");
    assert_eq!(events[1].1["status"], serde_json::json!("cancelled"));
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
async fn an_execution_without_a_model_fails_with_model_unset() {
    let Some(fixture) = fixture(None, Vec::new()).await else {
        return;
    };
    sqlx::query!(
        r#"DELETE FROM settings WHERE tenant_id = $1 AND key LIKE 'agent.%'"#,
        fixture.tenant_id
    )
    .execute(&fixture.pool)
    .await
    .expect("clear the model family");
    let session_id = fixture.mention("hello <@agent>").await;
    let session = fixture.wait_for(session_id, &[SessionStatus::Failed]).await;
    assert_eq!(session.error_code.as_deref(), Some("model.unset"));
    assert_eq!(fixture.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_provider_failure_before_any_token_retries_with_the_fallback_model() {
    let Some(fixture) = fixture(None, vec![vec![publish_call("call_1", "the api is down")]]).await
    else {
        return;
    };
    sqlx::query!(
        r#"INSERT INTO settings (tenant_id, key, value, agent_id)
           VALUES ($1, 'agent.model.fallback', to_jsonb('fake-2'::text), $2)"#,
        fixture.tenant_id,
        fixture.agent_id
    )
    .execute(&fixture.pool)
    .await
    .expect("a fallback row");
    fixture.fail_fast.store(1, Ordering::SeqCst);
    let session_id = fixture.mention("which service is down? <@agent>").await;
    let session = fixture
        .wait_for(session_id, &[SessionStatus::Done, SessionStatus::Failed])
        .await;
    assert_eq!(session.status, SessionStatus::Done);
    assert_eq!(
        fixture.calls.load(Ordering::SeqCst),
        3,
        "the failed primary attempt, the fallback turn that publishes, the closing turn"
    );
    let logged = sqlx::query!(
        r#"SELECT data FROM events
           WHERE tenant_id = $1 AND session_id = $2 AND category = 'model' AND type = 'call'
           ORDER BY created_at, id"#,
        fixture.tenant_id,
        session_id
    )
    .fetch_all(&fixture.pool)
    .await
    .expect("the model/call events");
    let models = logged
        .iter()
        .map(|row| row.data["model"].as_str().unwrap_or_default().to_string())
        .collect::<Vec<_>>();
    assert_eq!(
        models,
        vec!["fake-2".to_string(), "fake-1".to_string()],
        "the fallback model carried the publishing turn, the primary recovered on the next one"
    );
}

#[tokio::test]
async fn a_mid_stream_failure_does_not_retry_the_fallback_model() {
    let Some(fixture) = fixture(None, vec![vec![publish_call("call_1", "the api is down")]]).await
    else {
        return;
    };
    sqlx::query!(
        r#"INSERT INTO settings (tenant_id, key, value, agent_id)
           VALUES ($1, 'agent.model.fallback', to_jsonb('fake-2'::text), $2)"#,
        fixture.tenant_id,
        fixture.agent_id
    )
    .execute(&fixture.pool)
    .await
    .expect("a fallback row");
    fixture.fail_mid_stream.store(1, Ordering::SeqCst);
    let session_id = fixture.mention("which service is down? <@agent>").await;
    let session = fixture
        .wait_for(session_id, &[SessionStatus::Done, SessionStatus::Failed])
        .await;
    assert_eq!(session.status, SessionStatus::Failed);
    assert_eq!(session.error_code.as_deref(), Some("provider.call_failed"));
    assert_eq!(
        fixture.calls.load(Ordering::SeqCst),
        1,
        "a stream that dropped after a delta is never retried"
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
    assert_eq!(
        resumed.status,
        SessionStatus::Running,
        "the answer arms the session in its own transaction"
    );
    fixture.adopt_and_run(session_id).await;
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
        execution_id: Uuid::new_v4(),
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
async fn a_restart_replays_what_was_in_flight_and_keeps_what_waits_for_a_person() {
    let Some(fixture) = fixture(None, Vec::new()).await else {
        return;
    };
    let session_id = fixture.mention_without_start("hello <@agent>").await;
    let waiting_id = fixture
        .mention_in_new_thread_without_start("hello again <@agent>")
        .await;
    sqlx::query!(
        r#"UPDATE agent_sessions SET status = 'waiting_user' WHERE id = $1"#,
        waiting_id
    )
    .execute(&fixture.pool)
    .await
    .expect("a waiting session");

    let reconciled = reconcile(&fixture.pool, &fixture.state.queue, Some(fixture.tenant_id))
        .await
        .expect("a reconciliation");
    assert_eq!(
        reconciled, 0,
        "both running rows still hold their wake job: the redelivery replays them, boot does not duplicate it"
    );

    let replayed = super::load(&fixture.state, fixture.tenant_id, session_id)
        .await
        .expect("the replayed session");
    assert_eq!(
        replayed.status,
        SessionStatus::Running,
        "a running row with a queued job is left for its redelivery"
    );
    assert_eq!(
        crate::queue::queue_rows(&fixture.pool, &fixture.state.queue, session_id)
            .await
            .len(),
        1,
        "the original job is still the only one"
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

/// The replay counter of a session row, read straight from the database.
async fn replays_of(pool: &PgPool, session_id: Uuid) -> i32 {
    sqlx::query_scalar!(
        r#"SELECT replay_attempts FROM agent_sessions WHERE id = $1"#,
        session_id
    )
    .fetch_one(pool)
    .await
    .expect("the session row")
}

/// Claims a session and unwraps the claimed row, for the tests that expect the
/// claim to succeed.
async fn claimed(fixture: &Fixture, session_id: Uuid) -> super::SessionRow {
    match super::claim(&fixture.state, fixture.tenant_id, session_id)
        .await
        .expect("a claim")
    {
        super::ClaimOutcome::Claimed(row) => row,
        super::ClaimOutcome::Refused => panic!("the session is claimable, got a refusal"),
        super::ClaimOutcome::Poisoned(_) => panic!("the session is claimable, got a poison"),
    }
}

#[tokio::test]
async fn an_armed_claim_adopts_the_lease_and_keeps_its_execution() {
    let Some(fixture) = fixture(None, Vec::new()).await else {
        return;
    };
    let session_id = fixture.mention_without_start("hello <@agent>").await;
    let (armed_execution, _, _) = lease_of(&fixture.pool, session_id).await;
    let armed_execution = armed_execution.expect("the waking transaction mints an execution id");

    let claimed = claimed(&fixture, session_id).await;
    assert_eq!(claimed.status, SessionStatus::Running);
    assert_eq!(
        claimed.execution_id,
        Some(armed_execution),
        "the adoption runs the execution the waking transaction armed, not a new one"
    );
    let (execution_id, owner, expires) = lease_of(&fixture.pool, session_id).await;
    assert_eq!(execution_id, Some(armed_execution));
    assert_eq!(
        owner,
        Some(fixture.state.lease.owner),
        "the claim takes the lease of this process"
    );
    assert!(
        expires.expect("a claim sets the deadline") > chrono::Utc::now(),
        "the adopted lease is fresh"
    );
    assert_eq!(
        replays_of(&fixture.pool, session_id).await,
        0,
        "an adoption is the first claim of the execution, not a replay"
    );
}

#[tokio::test]
async fn an_idle_session_is_not_claimable() {
    let Some(fixture) = fixture(None, Vec::new()).await else {
        return;
    };
    let session_id = fixture.mention("first <@agent>").await;
    fixture.wait_for(session_id, &[SessionStatus::Done]).await;

    let claimed = super::claim(&fixture.state, fixture.tenant_id, session_id)
        .await
        .expect("a claim");
    assert!(
        matches!(claimed, super::ClaimOutcome::Refused),
        "every job is enqueued by a transaction that already armed its row: a job that finds an idle row is stale and must not start a new execution"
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

    let claimed = claimed(&fixture, session_id).await;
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
    assert_eq!(
        replays_of(&fixture.pool, session_id).await,
        1,
        "the handover counts one replay against the poison pill"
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
        matches!(claimed, super::ClaimOutcome::Refused),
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
async fn a_finish_carrying_a_stale_execution_id_or_owner_does_not_touch_the_row() {
    let Some(fixture) = fixture(None, Vec::new()).await else {
        return;
    };
    let session_id = fixture.mention_without_start("hello <@agent>").await;
    let claimed = claimed(&fixture, session_id).await;
    let execution_id = claimed
        .execution_id
        .expect("a claimed session carries an execution id");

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

    let other = fixture.second_state();
    let foreign = super::finish(
        &other,
        fixture.tenant_id,
        session_id,
        execution_id,
        SessionStatus::Done,
        None,
    )
    .await
    .expect("a finish");
    assert!(
        foreign.is_none(),
        "a relay keeps the same execution id, so the owner fence is what fences off the previous incarnation"
    );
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
        max_replays: 3,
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
async fn the_reconciliation_leaves_fresh_leases_and_queued_jobs_and_reenqueues_the_rest() {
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
    crate::queue::delete_queue_rows(&fixture.pool, &fixture.state.queue, bare_id).await;

    let reconciled = reconcile(&fixture.pool, &fixture.state.queue, Some(fixture.tenant_id))
        .await
        .expect("a reconciliation");
    assert_eq!(
        reconciled, 1,
        "only the lease-less row without a job is re-enqueued: the fresh lease is left to its worker, and the expired-lease row still holds its job"
    );

    let fresh = super::load(&fixture.state, fixture.tenant_id, fresh_id)
        .await
        .expect("the fresh session");
    assert_eq!(
        fresh.status,
        SessionStatus::Running,
        "a running session with a fresh lease is left untouched: a live worker may hold it"
    );
    let (_, owner, _) = lease_of(&fixture.pool, fresh_id).await;
    assert_eq!(owner, Some(other_worker), "the fresh lease is untouched");

    let expired = super::load(&fixture.state, fixture.tenant_id, expired_id)
        .await
        .expect("the expired session");
    assert_eq!(
        expired.status,
        SessionStatus::Running,
        "an orphaned row whose job still exists is left for the redelivery"
    );
    assert_eq!(
        crate::queue::queue_rows(&fixture.pool, &fixture.state.queue, expired_id)
            .await
            .len(),
        1,
        "the expired-lease row keeps its original job, not a duplicate"
    );

    let bare = super::load(&fixture.state, fixture.tenant_id, bare_id)
        .await
        .expect("the re-enqueued session");
    assert_eq!(
        bare.status,
        SessionStatus::Running,
        "a re-enqueued row stays running: the relay resumes it, nothing fails it"
    );
    let rows = crate::queue::queue_rows(&fixture.pool, &fixture.state.queue, bare_id).await;
    assert_eq!(rows.len(), 1, "the jobless row got exactly one new job");
    assert_eq!(
        rows[0].1["attempt"],
        serde_json::json!(1),
        "the re-enqueued job carries the replay it arms"
    );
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
        execution_id: Uuid::new_v4(),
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

/// Arms a session and gives it another worker's lease inside the same
/// transaction as the wake enqueue, so the job only becomes visible once the
/// lease is already set: the shape a redelivered job finds after a crash.
async fn arm_leased(fixture: &Fixture, body: &str, owner: Uuid, lease_sql: &str) -> Uuid {
    let mut tx = fixture.pool.begin().await.expect("a transaction");
    let message = sqlx::query_as!(
        shared::types::Message,
        r#"INSERT INTO messages (tenant_id, channel_id, thread_root_id, actor_account_id, kind, body)
           VALUES ($1, $2, $3, $4, 'text', $5)
           RETURNING id, tenant_id, channel_id, thread_root_id, session_id, actor_account_id,
                     actor_agent_id, kind, body, payload, external_origin, created_at"#,
        fixture.tenant_id,
        fixture.channel_id,
        fixture.root_id,
        fixture.account_id,
        body
    )
    .fetch_one(&mut *tx)
    .await
    .expect("a message");
    let opened = enqueue_mention(&mut tx, fixture.tenant_id, fixture.agent_id, &message)
        .await
        .expect("a queue entry");
    let session_id = opened.expect("the mention arms a session");
    let sql = format!(
        "UPDATE agent_sessions SET lease_owner = $2, lease_expires_at = {lease_sql} WHERE id = $1"
    );
    sqlx::query(&sql)
        .bind(session_id)
        .bind(owner)
        .execute(&mut *tx)
        .await
        .expect("a lease");
    enqueue_wake(&mut tx, &fixture.state.queue, fixture.tenant_id, session_id)
        .await
        .expect("a wake job");
    tx.commit().await.expect("a commit");
    session_id
}

/// The worker role end to end, through the real posting path: a mention posts
/// in its transaction with the wake job enqueued, the worker dequeues it,
/// claims the armed session, executes, and removes the job.
#[tokio::test]
async fn a_worker_dequeues_the_wake_executes_and_removes_the_job() {
    let Some(fixture) = fixture_with_worker(
        None,
        vec![vec![publish_call("call_1", "the api is down")]],
        test_worker_config(),
    )
    .await
    else {
        return;
    };
    sqlx::query!(
        r#"INSERT INTO channel_members (tenant_id, channel_id, agent_id) VALUES ($1, $2, $3)"#,
        fixture.tenant_id,
        fixture.channel_id,
        fixture.agent_id
    )
    .execute(&fixture.pool)
    .await
    .expect("a membership");

    let mut tx = fixture.pool.begin().await.expect("a transaction");
    let posted = crate::messages::post(
        &mut tx,
        &fixture.state.queue,
        fixture.tenant_id,
        crate::messages::NewMessage {
            channel_id: fixture.channel_id,
            thread_root_id: Some(fixture.root_id),
            author: crate::messages::Author::Account(fixture.account_id),
            kind: "text",
            body: &format!("which service is down? <@{}>", fixture.agent_id),
        },
    )
    .await
    .expect("a post");
    tx.commit().await.expect("a commit");
    crate::messages::announce(&fixture.state, &posted).await;

    let session_id = session_of(&fixture, fixture.agent_id)
        .await
        .expect("the mention armed a session");
    let session = fixture
        .wait_for(session_id, &[SessionStatus::Done, SessionStatus::Failed])
        .await;
    assert_eq!(session.status, SessionStatus::Done);
    assert_eq!(
        fixture.answers(session_id).await,
        vec!["the api is down".to_string()],
        "the solo default end to end: a mention is answered in the thread"
    );
    fixture.wait_for_job_gone(session_id).await;

    let events = fixture.wait_for_events(session_id, 4).await;
    let types: Vec<&str> = events
        .iter()
        .map(|(event_type, _, _)| event_type.as_str())
        .collect();
    assert_eq!(
        types,
        vec!["queued", "dequeued", "started", "finished"],
        "the wake is queued in the message transaction, dequeued by the worker, started, then finished"
    );
}

/// Decision D1: the wake job is enqueued inside the message transaction, so a
/// rolled back message leaves neither a session nor a job, and a committed one
/// leaves both.
#[tokio::test]
async fn a_rolled_back_message_leaves_no_job_and_no_session() {
    let Some(fixture) = fixture(None, Vec::new()).await else {
        return;
    };
    let body = "which service is down? <@agent>";

    let mut tx = fixture.pool.begin().await.expect("a transaction");
    let message = sqlx::query_as!(
        shared::types::Message,
        r#"INSERT INTO messages (tenant_id, channel_id, thread_root_id, actor_account_id, kind, body)
           VALUES ($1, $2, $3, $4, 'text', $5)
           RETURNING id, tenant_id, channel_id, thread_root_id, session_id, actor_account_id,
                     actor_agent_id, kind, body, payload, external_origin, created_at"#,
        fixture.tenant_id,
        fixture.channel_id,
        fixture.root_id,
        fixture.account_id,
        body
    )
    .fetch_one(&mut *tx)
    .await
    .expect("a message");
    let opened = enqueue_mention(&mut tx, fixture.tenant_id, fixture.agent_id, &message)
        .await
        .expect("a queue entry");
    let session_id = opened.expect("the mention arms a session");
    enqueue_wake(&mut tx, &fixture.state.queue, fixture.tenant_id, session_id)
        .await
        .expect("a wake job");
    tx.rollback().await.expect("a rollback");

    assert!(
        crate::queue::queue_rows(&fixture.pool, &fixture.state.queue, session_id)
            .await
            .is_empty(),
        "a rolled back enqueue never happened"
    );
    let sessions = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM agent_sessions WHERE id = $1"#,
        session_id
    )
    .fetch_one(&fixture.pool)
    .await
    .expect("a count");
    assert_eq!(sessions, 0, "a rolled back arming never happened");

    let session_id = fixture.mention_without_start(body).await;
    let rows = crate::queue::queue_rows(&fixture.pool, &fixture.state.queue, session_id).await;
    assert_eq!(rows.len(), 1, "a committed wake leaves its job");
    assert_eq!(
        rows[0].1,
        serde_json::json!({
            "tenant_id": fixture.tenant_id,
            "session_id": session_id,
            "attempt": 1,
        }),
        "the payload is the validated job shape"
    );
}

/// A refused claim — the session runs under another worker's fresh lease —
/// never deletes the job and never starts an execution: the visibility timeout
/// redelivers it until the lease expires.
#[tokio::test]
async fn a_refused_claim_leaves_the_job_for_the_visibility_retry() {
    let config = crate::worker::WorkerConfig {
        visibility_timeout: Duration::from_secs(1),
        visibility_heartbeat: Duration::from_millis(500),
        poll: Duration::from_millis(20),
    };
    let Some(fixture) = fixture_with_worker(None, Vec::new(), config).await else {
        return;
    };
    let other_worker = Uuid::new_v4();
    let session_id = arm_leased(
        &fixture,
        "hello <@agent>",
        other_worker,
        "now() + interval '1 minute'",
    )
    .await;

    tokio::time::sleep(Duration::from_millis(2500)).await;

    let session = super::load(&fixture.state, fixture.tenant_id, session_id)
        .await
        .expect("the session");
    assert_eq!(
        session.status,
        SessionStatus::Running,
        "the refused claim changed nothing"
    );
    assert_eq!(
        fixture.calls.load(Ordering::SeqCst),
        0,
        "no execution ran while another worker holds the fresh lease"
    );
    let rows = crate::queue::queue_rows(&fixture.pool, &fixture.state.queue, session_id).await;
    assert_eq!(
        rows.len(),
        1,
        "the refused job stays queued for the visibility timeout to retry"
    );
    let (_, owner, _) = lease_of(&fixture.pool, session_id).await;
    assert_eq!(
        owner,
        Some(other_worker),
        "the other worker's lease is intact"
    );
}

/// The solo restart interaction: the previous incarnation died holding a fresh
/// lease, so the boot reconciliation left the row `running`. The queued job
/// redelivers, the claim refuses while the lease is fresh, and hands the same
/// execution over once it expires — the recovery path, end to end.
#[tokio::test]
async fn a_dead_workers_fresh_lease_is_recovered_by_redelivery_and_handover() {
    let config = crate::worker::WorkerConfig {
        visibility_timeout: Duration::from_secs(1),
        visibility_heartbeat: Duration::from_millis(500),
        poll: Duration::from_millis(20),
    };
    let Some(fixture) = fixture_with_worker(
        None,
        vec![vec![publish_call("call_1", "the api is down")]],
        config,
    )
    .await
    else {
        return;
    };
    let dead_worker = Uuid::new_v4();
    let session_id = arm_leased(
        &fixture,
        "hello <@agent>",
        dead_worker,
        "now() + interval '2 seconds'",
    )
    .await;
    let (armed_execution, _, _) = lease_of(&fixture.pool, session_id).await;
    let armed_execution = armed_execution.expect("the waking transaction minted an execution id");

    let session = fixture
        .wait_for(session_id, &[SessionStatus::Done, SessionStatus::Failed])
        .await;
    assert_eq!(
        session.status,
        SessionStatus::Done,
        "the redelivered job handed the execution over once the dead worker's lease expired"
    );
    let (execution_id, owner, _) = lease_of(&fixture.pool, session_id).await;
    assert_eq!(
        execution_id,
        Some(armed_execution),
        "the handover relays the same execution, it is not a new one"
    );
    assert_eq!(
        owner,
        Some(fixture.state.lease.owner),
        "the recovering worker took over the lease"
    );
    assert_eq!(
        fixture.answers(session_id).await,
        vec!["the api is down".to_string()],
        "the relayed execution finished its work"
    );
    fixture.wait_for_job_gone(session_id).await;
}

/// Runs the publish tool in a fresh tool context — what a new incarnation of an
/// execution has — and returns what the model would read.
async fn run_publish(
    fixture: &Fixture,
    session: &Session,
    execution_id: Uuid,
) -> crate::tools::Outcome {
    let context = crate::tools::ToolContext {
        state: &fixture.state,
        session,
        tenant_id: fixture.tenant_id,
        execution_id,
        tool_output_chars: 20_000,
    };
    let call = ToolCall {
        id: "call_1".to_string(),
        name: crate::tools::PUBLISH_TOOL.to_string(),
        args: serde_json::json!({ "message": "the api is down" }),
    };
    crate::tools::dispatch(&context, &call).await
}

/// Decision D7: the one-message-per-execution guard is a transcript marker
/// keyed by the execution id, so it survives a relay handover — a new execution
/// context with the same execution id is still refused — while a genuinely new
/// execution may publish again.
#[tokio::test]
async fn a_publish_marker_survives_a_relayed_execution() {
    let Some(fixture) = fixture(None, Vec::new()).await else {
        return;
    };
    let session = loaded_session(&fixture).await;
    let execution_id = Uuid::new_v4();

    let first = run_publish(&fixture, &session, execution_id).await;
    assert!(
        matches!(first, crate::tools::Outcome::Published(_)),
        "the first incarnation publishes"
    );

    let relayed = run_publish(&fixture, &session, execution_id).await;
    match relayed {
        crate::tools::Outcome::Result(result) => {
            assert!(result.is_error, "the relayed execution is refused");
            assert!(
                result.content.contains("already published"),
                "the model is told why: {}",
                result.content
            );
        }
        _ => panic!("a relayed execution must not publish a second message"),
    }

    let next = run_publish(&fixture, &session, Uuid::new_v4()).await;
    assert!(
        matches!(next, crate::tools::Outcome::Published(_)),
        "a new execution id is a new execution and may publish"
    );
    assert_eq!(
        fixture.answers(session.id).await.len(),
        2,
        "one message per execution, not one per incarnation"
    );

    let after = super::load(&fixture.state, fixture.tenant_id, session.id)
        .await
        .expect("the session");
    assert!(after.transcript.validate().is_ok());
    let markers = after
        .transcript
        .entries
        .iter()
        .filter(|entry| matches!(entry, Entry::Marker { .. }))
        .count();
    assert_eq!(markers, 2, "one marker per publishing execution");
}

/// Roadmap step 5 (D8): a stop written by another process — the api role of
/// a split deployment, simulated by a second `AppState` over the same database
/// — reaches the execution this process holds, through the NOTIFY alone. The
/// provider stream is blocked on the gate the whole time, so only the
/// notification can end the execution: the cooperative boundary fallback
/// cannot fire while no turn completes.
#[tokio::test]
async fn a_stop_reaches_a_worker_held_execution_in_split_mode() {
    let gate = Arc::new(Notify::new());
    let Some(mut fixture) =
        fixture_with_worker(Some(gate.clone()), Vec::new(), test_worker_config()).await
    else {
        return;
    };
    fixture.listen_stops().await;
    let api = fixture.second_state();

    let session_id = fixture.mention_without_start("hello <@agent>").await;
    fixture.wait_for_calls(1).await;

    let stopped = super::stop(&api, fixture.tenant_id, session_id)
        .await
        .expect("a stop from the other process");
    assert_eq!(stopped.status, SessionStatus::Cancelled);

    fixture.wait_for_job_gone(session_id).await;
    assert_eq!(
        fixture.calls.load(Ordering::SeqCst),
        1,
        "the execution aborted on the notification, mid-stream, without a further turn"
    );
    let session = super::load(&fixture.state, fixture.tenant_id, session_id)
        .await
        .expect("the session");
    assert_eq!(
        session.status,
        SessionStatus::Cancelled,
        "the aborted execution's own finish never overwrote the stop"
    );
    gate.notify_one();
}

/// Roadmap step 5 (D8), at-most-once delivery: a worker that misses the stop
/// notification — no listener ran here — still stops at its next tool
/// boundary, because the `cancelled` write is guarded and authoritative. The
/// missed notify costs latency (the stream runs to its end), not correctness.
#[tokio::test]
async fn a_missed_stop_notification_still_stops_at_the_next_boundary() {
    let gate = Arc::new(Notify::new());
    let Some(fixture) =
        fixture_with_worker(Some(gate.clone()), Vec::new(), test_worker_config()).await
    else {
        return;
    };
    let api = fixture.second_state();

    let session_id = fixture.mention_without_start("hello <@agent>").await;
    fixture.wait_for_calls(1).await;

    let stopped = super::stop(&api, fixture.tenant_id, session_id)
        .await
        .expect("a stop from the other process");
    assert_eq!(stopped.status, SessionStatus::Cancelled);

    gate.notify_one();
    fixture.wait_for_job_gone(session_id).await;
    let session = fixture
        .wait_for(session_id, &[SessionStatus::Cancelled])
        .await;
    assert_eq!(
        session.status,
        SessionStatus::Cancelled,
        "the boundary check stopped the execution and its fenced finish did not overwrite the stop"
    );
    assert_eq!(
        fixture.calls.load(Ordering::SeqCst),
        1,
        "no second turn was started after the stop"
    );
}

/// Roadmap step 5 (D8): worker-originated events reach the api role's rooms
/// in a split deployment. The listener runs on a second `AppState` — the api
/// process — and the events are emitted from the fixture's state, the worker
/// process. `session_updated` and `message_created` travel as id hints the
/// listener fetches back; a `session_delta` travels as its full frame, split
/// so every notify fits the 8000-byte payload limit.
#[tokio::test]
async fn a_worker_notify_reaches_the_api_room_in_split_mode() {
    let Some(mut fixture) = fixture(None, Vec::new()).await else {
        return;
    };
    let api = fixture.second_state();
    fixture.listen_ws(api.clone()).await;
    let mut room = api.ws_hub.subscribe(fixture.channel_id);

    let session_id = fixture.mention_without_start("hello <@agent>").await;
    let session = super::load(&fixture.state, fixture.tenant_id, session_id)
        .await
        .expect("the session");
    super::broadcast(&fixture.state, &session).await;
    let frame = next_frame(&mut room).await;
    let event: WsEvent = serde_json::from_str(&frame).expect("a ws event");
    match event {
        WsEvent::SessionUpdated {
            channel_id,
            session: pushed,
        } => {
            assert_eq!(channel_id, fixture.channel_id);
            assert_eq!(pushed.id, session_id, "the listener fetched the hinted row");
            assert_eq!(pushed.status, session.status);
        }
        other => panic!("expected a session_updated frame, got {other:?}"),
    }

    let mut tx = fixture.pool.begin().await.expect("a transaction");
    let posted = crate::messages::post(
        &mut tx,
        &fixture.state.queue,
        fixture.tenant_id,
        crate::messages::NewMessage {
            channel_id: fixture.channel_id,
            thread_root_id: Some(fixture.root_id),
            author: crate::messages::Author::Agent {
                agent_id: fixture.agent_id,
                session_id: Some(session_id),
            },
            kind: "text",
            body: "the api is down",
        },
    )
    .await
    .expect("a post");
    tx.commit().await.expect("a commit");
    crate::messages::announce(&fixture.state, &posted).await;
    let frame = next_frame(&mut room).await;
    let event: WsEvent = serde_json::from_str(&frame).expect("a ws event");
    match event {
        WsEvent::MessageCreated {
            channel_id,
            message,
        } => {
            assert_eq!(channel_id, fixture.channel_id);
            assert_eq!(message.id, posted.message.id);
            assert_eq!(message.body, "the api is down");
        }
        other => panic!("expected a message_created frame, got {other:?}"),
    }

    let big = "streamed text ".repeat(2_000);
    crate::notify::emit_session_delta(
        &fixture.state,
        fixture.channel_id,
        session_id,
        fixture.agent_id,
        &big,
    )
    .await;
    let mut reassembled = String::new();
    let mut frames = 0;
    while reassembled.len() < big.len() {
        let frame = next_frame(&mut room).await;
        let event: WsEvent = serde_json::from_str(&frame).expect("a ws event");
        match event {
            WsEvent::SessionDelta { delta, .. } => {
                reassembled.push_str(&delta);
                frames += 1;
            }
            other => panic!("expected a session_delta frame, got {other:?}"),
        }
    }
    assert!(
        frames > 1,
        "the overflowing delta was split into several frames"
    );
    assert_eq!(
        reassembled, big,
        "the split frames reassemble the original text"
    );
}

/// Roadmap step 5 (D8), solo regression: one process runs both roles, like
/// the default `FACTORY_ROLE=all` deployment. The stop round-trips through
/// the database and the process's own listener — the single code path, no
/// in-process fast path — and the room sees the cancelled state through the
/// same loop.
#[tokio::test]
async fn solo_all_a_stop_aborts_a_streaming_execution() {
    let gate = Arc::new(Notify::new());
    let Some(mut fixture) =
        fixture_with_worker(Some(gate.clone()), Vec::new(), test_worker_config()).await
    else {
        return;
    };
    fixture.listen_stops().await;
    let state = fixture.state.clone();
    fixture.listen_ws(state).await;
    let mut room = fixture.state.ws_hub.subscribe(fixture.channel_id);

    let session_id = fixture.mention_without_start("hello <@agent>").await;
    fixture.wait_for_calls(1).await;

    let stopped = super::stop(&fixture.state, fixture.tenant_id, session_id)
        .await
        .expect("a stop");
    assert_eq!(stopped.status, SessionStatus::Cancelled);

    fixture.wait_for_job_gone(session_id).await;
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let frame = next_frame(&mut room).await;
        let event: WsEvent = serde_json::from_str(&frame).expect("a ws event");
        match event {
            WsEvent::SessionUpdated { session, .. }
                if session.status == SessionStatus::Cancelled =>
            {
                assert_eq!(session.id, session_id);
                break;
            }
            WsEvent::SessionUpdated { .. } => {
                assert!(
                    tokio::time::Instant::now() < deadline,
                    "the room never learned the stop"
                );
            }
            other => panic!("expected a session_updated frame, got {other:?}"),
        }
    }
    gate.notify_one();
}

/// Roadmap step 6 (D6), boot replay end to end: an orphaned `running` row whose
/// job the queue lost is re-enqueued by the boot reconciliation, and a worker
/// relays the execution through the claim handover — same `execution_id`, one
/// replay counted, work finished, nothing user-visible failed.
#[tokio::test]
async fn a_boot_replay_reenqueues_an_orphaned_row_and_a_worker_relays_it() {
    let Some(mut fixture) = build_fixture(
        None,
        vec![vec![publish_call("call_1", "the api is down")]],
        test_lease(),
        None,
    )
    .await
    else {
        return;
    };
    let dead_worker = Uuid::new_v4();
    let session_id = arm_leased(
        &fixture,
        "hello <@agent>",
        dead_worker,
        "now() - interval '1 minute'",
    )
    .await;
    let (armed_execution, _, _) = lease_of(&fixture.pool, session_id).await;
    let armed_execution = armed_execution.expect("the waking transaction minted an execution id");
    crate::queue::delete_queue_rows(&fixture.pool, &fixture.state.queue, session_id).await;

    let reenqueued = reconcile(&fixture.pool, &fixture.state.queue, Some(fixture.tenant_id))
        .await
        .expect("a reconciliation");
    assert_eq!(reenqueued, 1, "the jobless orphaned row is re-enqueued");
    let rows = crate::queue::queue_rows(&fixture.pool, &fixture.state.queue, session_id).await;
    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0].1["attempt"],
        serde_json::json!(1),
        "the re-enqueued job carries the replay it arms"
    );

    fixture.start_worker(test_worker_config());
    let session = fixture
        .wait_for(session_id, &[SessionStatus::Done, SessionStatus::Failed])
        .await;
    assert_eq!(
        session.status,
        SessionStatus::Done,
        "the relayed execution finished its work"
    );
    let (execution_id, owner, _) = lease_of(&fixture.pool, session_id).await;
    assert_eq!(
        execution_id,
        Some(armed_execution),
        "the handover relays the same execution, it is not a new one"
    );
    assert_eq!(
        owner,
        Some(fixture.state.lease.owner),
        "the relaying worker took over the lease"
    );
    assert_eq!(
        replays_of(&fixture.pool, session_id).await,
        1,
        "the handover counted one replay against the poison pill"
    );
    assert_eq!(
        fixture.answers(session_id).await,
        vec!["the api is down".to_string()],
        "the relayed execution published its answer"
    );
    fixture.wait_for_job_gone(session_id).await;
    let events = fixture.wait_for_events(session_id, 5).await;
    assert!(
        events
            .iter()
            .any(|(event_type, _, _)| event_type == "recovering"),
        "the boot re-enqueue is logged as a recovery: {events:?}"
    );
}

/// Roadmap step 6, dedup story: if a re-enqueue ever duplicates an existing
/// job, the duplicates self-resolve — the claim refuses the second job while
/// the first execution holds a fresh lease, and the worker deletes it as stale
/// once the session is closed. One execution runs, never two.
#[tokio::test]
async fn a_duplicate_job_self_resolves_through_the_claim_guards() {
    let Some(mut fixture) = build_fixture(None, Vec::new(), test_lease(), None).await else {
        return;
    };
    let session_id = fixture.mention_without_start("hello <@agent>").await;
    let mut tx = fixture.pool.begin().await.expect("a transaction");
    crate::queue::enqueue(
        &mut tx,
        &fixture.state.queue,
        &crate::queue::WakeJob {
            tenant_id: fixture.tenant_id,
            session_id,
            attempt: 1,
        },
    )
    .await
    .expect("a duplicate job");
    tx.commit().await.expect("a commit");
    assert_eq!(
        crate::queue::queue_rows(&fixture.pool, &fixture.state.queue, session_id)
            .await
            .len(),
        2,
        "the scene holds two jobs for one session"
    );

    fixture.start_worker(crate::worker::WorkerConfig {
        visibility_timeout: Duration::from_secs(1),
        visibility_heartbeat: Duration::from_millis(500),
        poll: Duration::from_millis(20),
    });
    let session = fixture
        .wait_for(session_id, &[SessionStatus::Done, SessionStatus::Failed])
        .await;
    assert_eq!(session.status, SessionStatus::Done);
    fixture.wait_for_job_gone(session_id).await;
    assert_eq!(
        fixture.calls.load(Ordering::SeqCst),
        2,
        "exactly one execution ran: the duplicate was refused, then deleted as stale"
    );
    assert_eq!(
        replays_of(&fixture.pool, session_id).await,
        0,
        "the duplicate never handed over: it was refused on the fresh lease"
    );
}

/// Roadmap step 6 (D6), poison pill boundary: handovers increment
/// `replay_attempts`, and the claim that would exceed the bound fails the
/// session with `session.replay_exhausted` instead of relaying it — fail-fast,
/// no extra queue cycle.
#[tokio::test]
async fn the_poison_pill_fails_the_session_at_the_claim_that_would_exceed_the_bound() {
    let Some(fixture) = fixture(None, Vec::new()).await else {
        return;
    };
    let session_id = fixture.mention_without_start("hello <@agent>").await;
    let (armed_execution, _, _) = lease_of(&fixture.pool, session_id).await;
    let armed_execution = armed_execution.expect("an execution id");
    let max = fixture.state.lease.max_replays;

    sqlx::query!(
        r#"UPDATE agent_sessions SET replay_attempts = $2 WHERE id = $1"#,
        session_id,
        i32::try_from(max).expect("a small bound") - 1
    )
    .execute(&fixture.pool)
    .await
    .expect("a replay count");
    lease_as(&fixture.pool, session_id, Uuid::new_v4(), true).await;

    let handed_over = claimed(&fixture, session_id).await;
    assert_eq!(
        handed_over.execution_id,
        Some(armed_execution),
        "the last allowed handover still relays the same execution"
    );
    assert_eq!(
        replays_of(&fixture.pool, session_id).await,
        i32::try_from(max).expect("a small bound"),
        "the handover incremented the replay counter to the bound"
    );

    lease_as(&fixture.pool, session_id, fixture.state.lease.owner, true).await;
    let poisoned = super::claim(&fixture.state, fixture.tenant_id, session_id)
        .await
        .expect("a claim");
    let super::ClaimOutcome::Poisoned(session) = poisoned else {
        panic!("the claim that would exceed the bound poisons the session");
    };
    assert_eq!(session.status, SessionStatus::Failed);
    assert_eq!(
        session.error_code.as_deref(),
        Some("session.replay_exhausted")
    );
    assert_eq!(
        session.error_message.as_deref(),
        Some("the session was interrupted too many times and could not be replayed"),
        "a clean English detail, never a raw error"
    );
    assert_eq!(
        replays_of(&fixture.pool, session_id).await,
        i32::try_from(max).expect("a small bound"),
        "the poison does not count itself as a replay"
    );
    let (_, owner, _) = lease_of(&fixture.pool, session_id).await;
    assert_eq!(
        owner,
        Some(fixture.state.lease.owner),
        "the poison takes no lease: no execution starts"
    );

    let again = super::claim(&fixture.state, fixture.tenant_id, session_id)
        .await
        .expect("a claim");
    assert!(
        matches!(again, super::ClaimOutcome::Refused),
        "a failed session is never handed over again"
    );
}

/// Roadmap step 6 (D6), poison pill end to end: the worker dequeues the job of
/// an exhausted session, the claim fails it, the room is notified through the
/// WS fan-out, the job is consumed, and no further handover occurs — a stale
/// job for the failed session is deleted without starting an execution.
#[tokio::test]
async fn a_poisoned_claim_notifies_the_room_and_consumes_the_job() {
    let Some(mut fixture) = fixture_with_worker(None, Vec::new(), test_worker_config()).await
    else {
        return;
    };
    let api = fixture.second_state();
    fixture.listen_ws(api.clone()).await;
    let mut room = api.ws_hub.subscribe(fixture.channel_id);

    let session_id = fixture.mention_without_start("hello <@agent>").await;
    sqlx::query!(
        r#"UPDATE agent_sessions SET replay_attempts = $2 WHERE id = $1"#,
        session_id,
        i32::try_from(fixture.state.lease.max_replays).expect("a small bound")
    )
    .execute(&fixture.pool)
    .await
    .expect("a replay count");
    lease_as(&fixture.pool, session_id, Uuid::new_v4(), true).await;

    let session = fixture.wait_for(session_id, &[SessionStatus::Failed]).await;
    assert_eq!(
        session.error_code.as_deref(),
        Some("session.replay_exhausted")
    );
    assert_eq!(
        fixture.calls.load(Ordering::SeqCst),
        0,
        "no execution ever started"
    );
    fixture.wait_for_job_gone(session_id).await;

    let frame = next_frame(&mut room).await;
    let event: WsEvent = serde_json::from_str(&frame).expect("a ws event");
    match event {
        WsEvent::SessionUpdated {
            session: pushed, ..
        } => {
            assert_eq!(pushed.id, session_id);
            assert_eq!(pushed.status, SessionStatus::Failed);
            assert_eq!(
                pushed.error_code.as_deref(),
                Some("session.replay_exhausted"),
                "the room learns the failure through the notify"
            );
        }
        other => panic!("expected a session_updated frame, got {other:?}"),
    }

    let mut tx = fixture.pool.begin().await.expect("a transaction");
    crate::queue::enqueue(
        &mut tx,
        &fixture.state.queue,
        &crate::queue::WakeJob {
            tenant_id: fixture.tenant_id,
            session_id,
            attempt: 4,
        },
    )
    .await
    .expect("a stale job");
    tx.commit().await.expect("a commit");
    fixture.wait_for_job_gone(session_id).await;
    assert_eq!(
        fixture.calls.load(Ordering::SeqCst),
        0,
        "a stale job for the failed session is deleted, never executed"
    );
    let session = super::load(&fixture.state, fixture.tenant_id, session_id)
        .await
        .expect("the session");
    assert_eq!(session.status, SessionStatus::Failed);
    assert_eq!(
        session.error_code.as_deref(),
        Some("session.replay_exhausted"),
        "no further handover overwrote the failure"
    );
}

/// Roadmap step 6 (D6): replay triggers only on infra interruption, never on a
/// self-failed execution — the `finish()` path writes `failed`, the
/// reconciliation only re-enqueues `running` rows, and a stale job finding the
/// failed row is deleted without re-running it.
#[tokio::test]
async fn a_self_failed_execution_is_never_replayed() {
    let forever: Vec<Vec<ChatToolCall>> = (0..20)
        .map(|turn| {
            vec![ChatToolCall {
                id: format!("call_{turn}"),
                name: "nonexistent".to_string(),
                arguments: "{}".to_string(),
            }]
        })
        .collect();
    let Some(fixture) = fixture_with_worker(None, forever, test_worker_config()).await else {
        return;
    };
    let session_id = fixture.mention_without_start("loop forever <@agent>").await;
    let session = fixture.wait_for(session_id, &[SessionStatus::Failed]).await;
    assert_eq!(
        session.error_code.as_deref(),
        Some("session.too_many_steps"),
        "the execution failed itself through the finish path"
    );
    fixture.wait_for_job_gone(session_id).await;
    let calls = fixture.calls.load(Ordering::SeqCst);

    let reenqueued = reconcile(&fixture.pool, &fixture.state.queue, Some(fixture.tenant_id))
        .await
        .expect("a reconciliation");
    assert_eq!(
        reenqueued, 0,
        "the boot reconciliation only re-enqueues running rows"
    );
    assert!(
        crate::queue::queue_rows(&fixture.pool, &fixture.state.queue, session_id)
            .await
            .is_empty(),
        "no job was re-enqueued for the self-failed session"
    );

    let mut tx = fixture.pool.begin().await.expect("a transaction");
    crate::queue::enqueue(
        &mut tx,
        &fixture.state.queue,
        &crate::queue::WakeJob {
            tenant_id: fixture.tenant_id,
            session_id,
            attempt: 2,
        },
    )
    .await
    .expect("a stale job");
    tx.commit().await.expect("a commit");
    fixture.wait_for_job_gone(session_id).await;
    assert_eq!(
        fixture.calls.load(Ordering::SeqCst),
        calls,
        "the stale job was deleted without re-running the failed execution"
    );
    let session = super::load(&fixture.state, fixture.tenant_id, session_id)
        .await
        .expect("the session");
    assert_eq!(session.status, SessionStatus::Failed);
    assert_eq!(
        session.error_code.as_deref(),
        Some("session.too_many_steps")
    );
}

/// Roadmap step 6 (D6), graceful release unit: releasing a held lease zeroes
/// the row's lease deadline and the message's visibility timeout, fenced by
/// `execution_id` and `lease_owner`.
#[tokio::test]
async fn a_release_zeroes_the_lease_deadline_and_the_message_visibility() {
    let Some(fixture) = fixture(None, Vec::new()).await else {
        return;
    };
    let session_id = fixture.mention_without_start("hello <@agent>").await;
    let claimed = claimed(&fixture, session_id).await;
    let execution_id = claimed
        .execution_id
        .expect("a claimed session carries an execution id");
    let rows = crate::queue::queue_rows(&fixture.pool, &fixture.state.queue, session_id).await;
    let msg_id = rows[0].0;

    let released = crate::worker::release_lease(
        &fixture.state,
        session_id,
        fixture.tenant_id,
        execution_id,
        msg_id,
    )
    .await;
    assert!(released, "the held lease is released");
    let (_, owner, expires) = lease_of(&fixture.pool, session_id).await;
    assert_eq!(
        owner,
        Some(fixture.state.lease.owner),
        "the release keeps the owner: the next claim hands over, not adopts"
    );
    assert!(
        expires.expect("a deadline") <= chrono::Utc::now(),
        "the lease deadline is zeroed for a near-instant handover"
    );
    assert!(
        crate::queue::visibility_of(&fixture.pool, &fixture.state.queue, msg_id).await
            <= chrono::Utc::now(),
        "the message visibility is zeroed for an immediate redelivery"
    );

    let fenced = crate::worker::release_lease(
        &fixture.state,
        session_id,
        fixture.tenant_id,
        Uuid::new_v4(),
        msg_id,
    )
    .await;
    assert!(
        !fenced,
        "a release carrying a stale execution id touches nothing"
    );
}

/// The scene of a deploy: a worker holding an execution blocked on the gate,
/// then the shutdown signal. The worker loop is started with a triggerable
/// shutdown, the execution is in flight, the trigger stops the loop and
/// releases the held lease. Returns the scene once the loop has stopped.
struct DeployScene {
    fixture: Fixture,
    gate: Arc<Notify>,
    session_id: Uuid,
    armed_execution: Uuid,
    msg_id: i64,
}

async fn deploy_scene() -> Option<DeployScene> {
    let gate = Arc::new(Notify::new());
    let lease = super::Lease {
        owner: Uuid::new_v4(),
        ttl: chrono::Duration::seconds(30),
        heartbeat: chrono::Duration::seconds(3600),
        max_replays: 3,
    };
    let config = crate::worker::WorkerConfig {
        visibility_timeout: Duration::from_secs(60),
        visibility_heartbeat: Duration::from_secs(3600),
        poll: Duration::from_millis(20),
    };
    let fixture = build_fixture(
        Some(gate.clone()),
        vec![vec![publish_call("call_1", "the api is down")]],
        lease,
        None,
    )
    .await?;
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel();
    let first = {
        let state = fixture.state.clone();
        tokio::spawn(async move {
            let _ = crate::worker::run_until(state, config, async move {
                let _ = stop_rx.await;
            })
            .await;
        })
    };
    let session_id = fixture.mention_without_start("hello <@agent>").await;
    let (armed_execution, _, _) = lease_of(&fixture.pool, session_id).await;
    let armed_execution = armed_execution.expect("an execution id");
    fixture.wait_for_calls(1).await;
    let rows = crate::queue::queue_rows(&fixture.pool, &fixture.state.queue, session_id).await;
    let msg_id = rows[0].0;
    stop_tx.send(()).expect("the shutdown signal");
    first.await.expect("the worker loop stops");
    Some(DeployScene {
        fixture,
        gate,
        session_id,
        armed_execution,
        msg_id,
    })
}

/// Roadmap step 6 (D6), deploy semantics end to end: the shutdown signal stops
/// the worker loop, the release zeroes the held lease and the message
/// visibility, and a second worker relays the interrupted execution through
/// the claim handover — same `execution_id`, one replay counted, the late
/// finish of the interrupted incarnation fenced off. A deploy is a brief
/// interruption plus an automatic relay, not a user-visible failure.
#[tokio::test]
async fn a_shutdown_releases_the_lease_and_a_second_worker_relays_the_execution() {
    let Some(scene) = deploy_scene().await else {
        return;
    };
    let DeployScene {
        fixture,
        gate,
        session_id,
        armed_execution,
        msg_id,
    } = scene;
    let (_, _, expires) = lease_of(&fixture.pool, session_id).await;
    assert!(
        expires.expect("a deadline") <= chrono::Utc::now(),
        "the shutdown zeroed the held lease"
    );
    assert!(
        crate::queue::visibility_of(&fixture.pool, &fixture.state.queue, msg_id).await
            <= chrono::Utc::now(),
        "the shutdown zeroed the message visibility"
    );
    let session = super::load(&fixture.state, fixture.tenant_id, session_id)
        .await
        .expect("the session");
    assert_eq!(
        session.status,
        SessionStatus::Running,
        "the interrupted execution wrote no outcome"
    );

    let second_state = fixture.second_state();
    let second_owner = second_state.lease.owner;
    let second = {
        tokio::spawn(async move {
            let _ = crate::worker::run_until(
                second_state,
                test_worker_config(),
                std::future::pending::<()>(),
            )
            .await;
        })
    };
    let session = fixture
        .wait_for(session_id, &[SessionStatus::Done, SessionStatus::Failed])
        .await;
    assert_eq!(
        session.status,
        SessionStatus::Done,
        "the relayed execution finished its work"
    );
    let (execution_id, owner, _) = lease_of(&fixture.pool, session_id).await;
    assert_eq!(
        execution_id,
        Some(armed_execution),
        "the relay keeps the same execution"
    );
    assert_eq!(
        owner,
        Some(second_owner),
        "the second worker took over the lease"
    );
    assert_eq!(
        replays_of(&fixture.pool, session_id).await,
        1,
        "the handover counted one replay"
    );
    assert_eq!(
        fixture.answers(session_id).await,
        vec!["the api is down".to_string()],
        "the relayed execution published its answer"
    );

    gate.notify_one();
    tokio::time::sleep(Duration::from_millis(300)).await;
    let session = super::load(&fixture.state, fixture.tenant_id, session_id)
        .await
        .expect("the session");
    assert_eq!(
        session.status,
        SessionStatus::Done,
        "the interrupted incarnation's late finish is fenced off"
    );
    assert_eq!(
        fixture.answers(session_id).await,
        vec!["the api is down".to_string()],
        "no second message was published"
    );
    second.abort();
}
