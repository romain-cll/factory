# Execution architecture — durable queue, workers, leases

Status: validated design (decided with Romain on 2026-12-30), **fully implemented** — roadmap steps 1–7 merged (PRs #54–#62, 2026-12-31), including the [self-host runbook](./self-hosting.md). Amendments are dated inline.
Companion documents: [data-model.md](./data-model.md) (the map of every table and column, updated first), [priorisation.md](./priorisation.md), [self-hosting.md](./self-hosting.md) (the operational runbook).

This document describes how session executions are queued, claimed, run and recovered. It replaces the in-process wake path shipped with the messaging block (PR #51) and revises two data-model decisions: the queue technology (R16) and the "no fencing token" rule.

## 1. Regime

Factory is an **I/O-bound relay** between users and LLM providers:

- Users bring their own provider keys (BYOK). Rate limiting and budget capping of providers are not Factory's concern; the circuit breakers that exist are workspace-level spend guards, not queue regulators.
- Wakeups are human mentions plus future triggers (cron, webhooks, connector events). Target volume: **tens of thousands per day within a year** (~1/s average, bursty).
- Executions are **long**: seconds to hours. An agent may wait for a CI run to finish, poll a connector, or hold a `waiting_user` question open across a restart.

Two consequences drive every decision below:

1. The unit of work is a long-lived, mostly-idle future holding an open provider stream — not a short CPU-bound task.
2. Losing or duplicating an execution is user-visible (a lost answer, a double-published message), so correctness lives in the database, not in process memory.

## 2. Why the previous in-process architecture hit its limits

Before this design (state at PR #51, replaced by roadmap steps 1–4): the transaction that writes a message also appends to `agent_sessions.pending_inputs` and sets status `running`; then `announce()` (`crates/api/src/messages.rs`) pushes a `StartRequest` into an in-process `tokio::sync::mpsc::channel(64)`; a dedicated serial task `dispatch_starts` (`crates/api/src/sessions/wake.rs`) drains it and `tokio::spawn`s `execute_session`. The dispatcher exists because starting a session from *inside* an execution (an agent mentions another agent via the `publish` tool → `announce` → wake) would make the engine's futures self-referential and break their `Send` bound. `claim()` (`crates/api/src/sessions/mod.rs`) is a single guarded `UPDATE ... WHERE status IN ('done','cancelled','failed')` that acts as the lock enforcing one execution at a time. Boot reconciliation (`crates/api/src/sessions/boot.rs`) turns any `running` session at restart into `failed(interrupted)`. Stop uses an in-memory `Stops` registry of oneshot channels; WS rooms are in-process broadcast maps; the `publish` tool's one-message-per-execution guard is an in-memory flag (`already_published` in `crates/api/src/tools/mod.rs`).

This works at N=1 process and breaks structurally beyond it:

- **Blast radius of deploys and crashes from day one.** Every `running` session at restart becomes `failed(interrupted)`: a deploy kills every in-flight execution, and the user sees failures that are pure infrastructure noise. The in-memory stop registry and publish flag evaporate with the process.
- **Vertical ceiling.** One process bounds total concurrency (memory, open streams, the mpsc(64) buffer). Long executions make the bound hit early.
- **Impossibility of horizontal scaling.** The queue, the claim lock's meaning, the stop signal and the WS fan-out are all process-local. A second process would double-execute sessions, lose stops, and split WS rooms. There is no path from one process to N without redesign — which is exactly what this document is.

## 3. Target architecture

Same binary, two roles:

```text
                    ┌──────────────────────────────┐
  HTTP/WS clients ──▶│  api role                    │
                    │  auth, message writes,       │
                    │  enqueue (same transaction)  │
                    │  WS rooms (LISTEN/NOTIFY)    │
                    └──────────────┬───────────────┘
                                   │ INSERT job (pgmq)
                                   ▼
                    ┌──────────────────────────────┐
                    │  PostgreSQL                  │
                    │  business schema: state,     │
                    │  leases, transcript          │
                    │  pgmq schema: durable queue  │
                    │  LISTEN/NOTIFY: stop, fan-out│
                    └──────────────┬───────────────┘
                                   │ dequeue (visibility timeout)
                                   ▼
                    ┌──────────────────────────────┐
                    │  worker role (N replicas)    │
                    │  claim (lease) → execute_    │
                    │  session → fenced finish     │
                    │  heartbeats: lease + set_vt  │
                    └──────────────────────────────┘
```

- **api**: HTTP/WS, auth, message writes, enqueue. Stateless — any replica can take any request; scale it on request load.
- **worker**: dequeues jobs, runs `execute_session`. Designed for N workers; runs at N=1 for solo self-host (one command launches both roles). Cloud autoscaling is driven by **queue depth** (dequeued − queued wait), not CPU — workers are I/O-bound. Vertical scaling first in practice; the architecture allows horizontal scaling without redesign.
- **PostgreSQL is the central coordination point** for everything: state, queue, leases, notifications. No external broker, no Redis.

## 4. Decisions

### D1. Durable queue = pgmq

[pgmq](https://github.com/pgmq/pgmq) — a Postgres extension used in production by Supabase and Tembo — lives in **its own Postgres schema**, outside the business schema. It **replaces** the in-process `mpsc(64)` + `dispatch_starts`.

- Enqueue happens in the **same Postgres transaction** as the message insert + `pending_inputs` append, preserving the validated "two writes, one transaction" rule: a message can never exist in the thread without a queued wake, and never the reverse.
- Job payload: `tenant_id`, `session_id`, attempt counter.
- **Client: raw sqlx, not the official Rust crate** (amended 2026-12-30 after roadmap step 2, PR #55). The stable crate (0.33.x) has no transaction-coupled send, and the rewritten 0.34.0-alpha would put an unstable API on a critical path. The extension version is **pinned** (dev image `pg18-pgmq:v1.13.2`), all pgmq calls are isolated in `crates/api/src/queue.rs`, and `sqlx::query!` verifies them at compile time against the pinned schema — an extension upgrade is a deliberate, compile-checked event, and a future pgmq major would mean adapting one module. Reevaluable if the crate matures.
- R16 in the data model said "pg-boss in its own schema". pg-boss is a Node.js library — incompatible with the Rust backend. The *decision* (a durable queue in its own schema, outside the business tables) stands; the *technology* is revised to pgmq.

### D2. Topology: same binary, two roles

One binary, two roles (`api`, `worker`), so solo self-host stays **one command**. The split is a deployment concern, not a codebase fork: the worker role is the execution engine, the api role is the HTTP/WS surface, and both link the same crates.

### D3. The mpsc dispatcher disappears — structurally, not by migration

With a DB queue, "starting a session" means **INSERTing a row** — doable from inside an execution, in the same transaction as the `publish` tool's message insert. No future ever spawns another future, so the `Send` problem that motivated `dispatch_starts` disappears structurally. `mpsc(64)` and `dispatch_starts` are **deleted, not migrated**.

### D4. Invariants preserved

- **One execution at a time per session**, enforced by the DB claim on `agent_sessions`, extended with a lease (D5).
- **`pending_inputs` drained at tool-call boundaries**: inputs arriving during an execution pile in the queue and are drained in a burst at the next tool boundary — one burst costs one turn, not one per input. Unchanged.

### D5. Lease / heartbeat — revises "no fencing token"

The validated "no fencing token" decision (data model, Dec 14th) was valid only mono-process: with one process, a session never starts an execution while a call is in flight, so a stale result cannot exist. At N workers it no longer holds, and fencing becomes required.

`agent_sessions` gains, via an **additive migration documented in data-model.md first**:

| Column | Type | Role |
| --- | --- | --- |
| `execution_id` | uuid | Identifies the current execution; set at claim, checked at finish |
| `lease_owner` | uuid | Worker instance id holding the lease |
| `lease_expires_at` | timestamptz | Lease deadline, heartbeated during execution |
| `replay_attempts` | int | Replay counter for the poison pill (D6) |

- **Claim** (amended 2026-12-31 after step 4, PR #58, owner-validated): the writing transaction **arms** the row (`running` + `execution_id` minted) in the same transaction as the enqueue, so a legitimate job always finds a `running` row. Claim = one guarded `UPDATE` with four outcomes:
  - `running` with **no lease** → **adopt**: the worker takes the lease (the commit→dequeue window);
  - `running` with an **expired** lease → **handover of the same execution**: the relay keeps the same `execution_id`, it is not a new execution;
  - `running` with a **fresh** lease → **refused** (another worker holds it; the job waits for the visibility timeout);
  - **idle row** (`done`/`cancelled`/`failed`) → the job is **stale and deleted, no execution starts**: only the writing transaction can arm a session, so a job finding an idle row means a stop or a finish happened in between — executing would override the stop or re-run a finished session (this closes the stop-override race and the finish→redelivery double-publish window).
- **Heartbeats**: the worker extends `lease_expires_at` every 5–10 s (TTL 30 s) during the whole execution, **including provider streaming** (a background task), and heartbeats the pgmq message visibility (`set_vt`) every ~5 s with vt 10–15 s.
- **Finish is fenced** (amended 2026-12-31, PR #61, owner-validated): `UPDATE ... WHERE execution_id = $my_exec AND lease_owner = $my_owner`. A relay keeps the same `execution_id` (handover above), so the **owner fence** is what excludes the dead incarnation — a late finish from a dead worker can never overwrite a newer execution or the relay's outcome.
- The pgmq visibility timeout is only the **redelivery mechanism**; the **DB lease is the single arbiter** against double execution.

### D6. Crash / replay semantics

- Replay triggers **only on infra interruption** (worker crash, deploy), **never on self-failed executions** — those go straight to `failed` via `finish()`.
- Replay = job re-delivery. The resuming worker closes unanswered provider calls with error results (existing `close_unanswered`) and re-asks the model; the transcript is append-only and validated, so the relay restores invariant 1 (an `assistant` entry with calls is followed by their results).
- **Graceful shutdown (SIGTERM)**: stop dequeuing, explicitly release held leases (`lease_expires_at = now()`, `set_vt = 0`) → near-instant handover on deploys.
- Worst-case crash→relay delay ≈ max(vt, TTL) ≈ **15–30 s**.
- **Boot reconcile** (**active since PR #61**): `running` + fresh lease → leave it (another worker owns it); `running` + expired lease → **re-enqueue (replay)** instead of `failed(interrupted)`, existence-checked against the queue so no duplicate job is created. **Amendment 2026-12-30 (N=1)**: until the worker role exists (roadmap step 4), boot reconcile keeps the previous behavior and fails **every** `running` session at boot, regardless of lease freshness — mono-process, no other process can hold the lease, and leaving a fresh-lease row would strand it `running` with no executor and nothing re-polling it. The fresh-lease-leave rule above activates only when multiple processes can hold leases (step 4+, **active since PR #58**).
- **Poison pill** (amended 2026-12-31, PR #61, owner-validated): max **3 replays per execution** (`FACTORY_MAX_REPLAYS`, default 3; `replay_attempts` on the session row **resets at each arm** — the budget is per execution, not a session-lifetime counter), checked at **claim time** → fail-fast with error code `session.replay_exhausted` + WS notification, bounding user-visible delay. Replay count is expected to be marginal — workers are not supposed to crash; if they do, that is the bug to fix.
- An optional **"janitor"** task (polls expired leases and forces immediate redelivery) is explicitly **deferred**, to be added only if logs show the need.

### D7. Anti-double-publish guard: transcript marker

**Implemented in PR #58** (2026-12-31, pulled forward from roadmap step 6, owner-approved). The `publish` tool's one-message-per-execution rule rested on an in-memory flag, which would reset on relay — a relayed execution could publish a second message. The replacement:

- The `publish` tool writes a **marker entry** in the transcript jsonb (new `Entry` variant, e.g. `Marker { execution_id, kind: "published" }`) in the **same transaction** as the message insert, under `FOR UPDATE` on the session row.
- Keyed by `execution_id`, so it **survives replay handover** (D5-b relays the same `execution_id`).
- The marker is **internal only**: skipped in the provider projection (`message_of` in `crates/shared/src/projection.rs` becomes a `filter_map`), accepted in transcript `validate()`, filtered in desktop rendering. The compiler's exhaustive matches force explicit handling at every consumption point — the type system makes the error impossible.
- The alternative (dedup in the `messages` table via a new execution-id column) was **rejected**: it would need an early lock-in toward a fuzzy concept, violating the prioritization rules (we only create what is ~90% stable).

### D8. Stop & WS fan-out via LISTEN/NOTIFY

- `POST /stop` writes `cancelled` + a Postgres `NOTIFY` carrying the `session_id`; the worker holding the lease **LISTEN**s and aborts the open provider stream. This replaces the in-memory `Stops` registry — "a database row wakes nobody", but a notification does, and it reaches the worker that actually holds the stream, on any host.
- LISTEN/NOTIFY also carries `session_updated` / `session_delta` **fan-out from workers to the api's WS rooms**, so WS rooms no longer need to be process-local to the executor.

### D9. Observability: the log is the metric

The `events` table (partitioned by month) gains `session/queued`, `session/dequeued`, `session/started`, `session/finished`, `session/recovering` with precise timestamps.

- **Queue wait** = dequeued − queued: the saturation metric and the future autoscaling signal.
- **Execution duration** = finished − started: p50/p95/p99 used to **tune** lease TTL, heartbeat interval and vt — these are **tunable config constants, not hardcoded values**.
- Philosophy, unchanged from the data model: **no separate counters, we sum the log**.

### D10. Self-hosting

- pgmq requires the Postgres **extension installed** — installation, backups and tuning are documented in the [self-host runbook](./self-hosting.md) (roadmap step 7, this PR). The solo requirement remains **one command, no external broker**.
- In cloud: managed Postgres with HA (automatic failover standby, automated backups, PITR). Self-hosters manage their own backups.

## 5. Migration path — ordered 7-step roadmap

Each step is shippable and reversible. **All 7 steps are done** (steps 1–6 merged as PRs #54–#61 on 2026-12-31; step 7 = this PR).

1. **Instrumentation events on the current path.** Add `session/queued`, `session/started`, `session/finished` (and later `dequeued`/`recovering`) on the existing mpsc path. Baseline p50/p95/p99 of queue wait and execution duration before anything moves. **(done — PR #54)**
2. **pgmq in place + a `JobQueue` trait with two implementations** — `InProcess` (the current spawn) and `Pgmq` — running in **shadow mode**: every wake enqueues to both, only `InProcess` executes, logs compare. Validates payload shape, transaction coupling and pgmq operations under real load with zero behavior change. **(done — PR #55)**
3. **Lease/heartbeat additive migration + extended claim + fenced finish.** The four new `agent_sessions` columns, the extended claim, the fenced `finish`. Still N=1: the lease is exercised but never contended. Boot reconcile keeps the previous fail-all behavior at N=1 (**amendment 2026-12-30**: the fresh-lease/expired-lease distinction activates only with the worker role, step 4+). **(done — PR #57)**
4. **Worker role in the binary + switch from spawn to dequeue.** The api enqueues to pgmq only, in the message transaction; the worker dequeues and executes. `mpsc`/`dispatch_starts` are **deleted**. Shadow mode ends; `InProcess` implementation removed. The publish marker guard (D7) was pulled forward into this step (owner-approved). **(done — PR #58)**
5. **Stop + WS fan-out via LISTEN/NOTIFY.** The `Stops` registry and the in-process broadcast dependency for worker-originated events are replaced. **(done — PR #60)**
6. **Boot replay + poison pill + graceful shutdown.** Replay semantics (re-enqueue instead of `failed(interrupted)`), `replay_attempts` enforcement at claim time, SIGTERM graceful lease release. (The transcript `Marker` guard was pulled forward and shipped in step 4, PR #58.) **(done — PR #61)**
7. **Docs and self-host runbook.** pgmq extension installation, backup guidance, tuning constants (TTL, heartbeat, vt) with the log-derived values from step 1. **(done — this PR**: [self-hosting.md](./self-hosting.md))

## 6. Risks and open points

- **Exact TTL / heartbeat / vt values** are tuned from the step-1 logs (execution-duration p50/p95/p99), not fixed in this document. They are config constants; the 5–10 s / 30 s / 10–15 s figures above are the starting points.
- **Janitor deferred**: if crash→relay delays in logs exceed the ~15–30 s bound often enough to matter, add the janitor task that polls expired leases and forces immediate redelivery. Only then.
- **pgmq extension install step**: self-hosters must install the extension (`CREATE EXTENSION pgmq` in its own schema); the [self-host runbook](./self-hosting.md) (step 7, this PR) carries this, and the solo "one command" story keeps covering it (the dev `docker compose` image ships the extension).
- **Replay correctness rests on the transcript** (replay active since PR #61): `close_unanswered` + `validate()` must keep holding under replay; the marker entry (D7, implemented in PR #58, desktop rendering filter shipped) adds a new variant every consumer must handle — the exhaustive matches are the safety net.
- **LISTEN/NOTIFY delivery is at-most-once per connection**: a worker that misses a stop notification still stops at its next boundary (the `cancelled` status write is guarded and authoritative), so a missed notify costs latency, not correctness. Connection loss/reconnect handling on the LISTEN side is an implementation detail to get right in step 5.
- **Queue depth as autoscaling signal** assumes `session/queued`/`session/dequeued` timestamps are reliable; clock skew between api and worker hosts is bounded by using DB time (`now()`) for both events.
