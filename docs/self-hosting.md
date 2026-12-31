# Self-hosting Factory — operational runbook

Status: written 2026-12-31 (roadmap step 7), accurate against the merged execution architecture (PRs #54–#61). Companion documents: [architecture-execution.md](./architecture-execution.md) (the decisions this runbook operates), [data-model.md](./data-model.md) (the map of every table), [priorisation.md](./priorisation.md).

Audience: someone running Factory **solo** on their own machine or server. Everything below is verified against the code; env var names and defaults are the ones read in `crates/api/src/main.rs`, `crates/api/src/worker.rs` and `crates/api/src/sessions/lease.rs`.

## 1. Requirements

- **Postgres with the pgmq extension — mandatory, not optional.** The durable wake queue (decision D1) lives in the pgmq schema, and boot setup `ensure_pgmq` (`crates/api/src/queue.rs`) runs `CREATE EXTENSION IF NOT EXISTS pgmq` + `pgmq.create` on every boot, under an advisory lock. **A missing extension is fatal at boot** — the process exits with the database error (PR #58 made the queue the only wake path). The extension version is **pinned**: the dev image is `ghcr.io/pgmq/pg18-pgmq:v1.13.2`, and the root `Dockerfile.postgres` derives `postgres:18-alpine` from it (pure-SQL extension, files copied in; alpine keeps the postgres uid so existing dev volumes keep working). The root `docker-compose.yml` builds that image for the `postgres` service — the dev compose ships the extension, so `docker compose up -d postgres` is enough locally. On your own Postgres install, install pgmq 1.13.2 and let boot create the extension and the queue (the database user needs `CREATE EXTENSION` rights on first boot).
- **The secrets master key** — `FACTORY_SECRETS_MASTER_KEY`, 64 hex chars (32 bytes, generate with `openssl rand -hex 32`). It encrypts the `secrets` table (provider keys, decision 4 of AGENTS.md): it lives **outside the database, never in the repo**. Without it set, the process boots on an all-zeros **dev key with a warning — do not use in production**. **Back it up separately from the database** (password manager, offline copy): lose it and every encrypted secret is unrecoverable — the data is still there, undecryptable.
- **The other signing secrets** — `FACTORY_ACCESS_TOKEN_SECRET` (signs access JWTs) and `FACTORY_HASH_PEPPER` (hashes OTP codes and refresh tokens in the DB), one per purpose, also `openssl rand -hex 32`. Each has a dev fallback that logs a warning; set all three outside dev.
- **`.env` + direnv** per [AGENTS.md](../AGENTS.md): copy `.env.example` to `.env` (git-ignored), adjust, `direnv allow`. Dev flow: `docker compose up -d postgres`, then `sqlx database create && sqlx migrate run`, then `cargo run -p api` (http://127.0.0.1:8080). Config cascade: `config/default.toml` → `config/<FACTORY_ENV>.toml` → `config/local.toml` (git-ignored) → environment. Note the two env var styles: double-underscore `FACTORY__*` (e.g. `FACTORY__DATABASE_URL`) goes through the config crate; single-underscore `FACTORY_*` flags (role, lease, worker timings, secrets) are read directly from the environment.

## 2. One-command solo (the default)

`FACTORY_ROLE` unset (or `all`, or any unknown value — with a warning) runs **both roles in one process**:

- the **api role**: HTTP/WS surface, auth, message writes, enqueue;
- the **worker role**: the dequeue loop that claims and runs executions;
- **both LISTEN loops** (`factory_stop` for stops, `factory_ws` for the WS fan-out).

Operationally that means: one process, one Postgres, one log stream. There is no external broker to run. The process is a single point of failure — but a crash costs an automatic relay (section 6), not a lost execution, and a deploy is graceful (SIGTERM, section 6). Solo and split deployments run the **identical code path** — the HTTP handler never touches process memory, everything goes through Postgres.

## 3. Split / cloud topology (hosted deployments)

- **`FACTORY_ROLE=api`** behind a load balancer: stateless, any replica takes any request; scale on request load. Each api replica also runs the `factory_ws` LISTEN loop that fans worker-originated events out to its local WS rooms.
- **`FACTORY_ROLE=worker`** as an autoscaling group driven by **queue depth, not CPU** — workers are I/O-bound (long-lived, mostly-idle futures holding open provider streams). The saturation signal is the queue wait from the `events` log: `session/dequeued` − `session/queued` (section 5).
- **Managed Postgres with HA**: automatic failover standby, automated backups, PITR. Postgres is the central coordination point for everything (state, queue, leases, notifications) — its availability is the deployment's availability.
- Every process, whatever its role, runs **boot reconciliation** at startup (`crates/api/src/sessions/boot.rs`): orphaned `running` rows are re-enqueued for replay. It is existence-checked and idempotent, so N replicas booting at once is safe.

## 4. Backups & restore

**Self-hosters own their backups.** Two things to back up, **separately**:

1. **Postgres** — the business schema *and* the pgmq schema (the queue holds in-flight wakes). Use your usual tool: `pg_dump`, volume snapshots, or WAL archiving + base backups for PITR. On the dev compose, the data lives in the `factory_pgdata` volume.
2. **The secrets master key** (`FACTORY_SECRETS_MASTER_KEY`) — offline, outside the database backup. A database restore without the key restores rows you cannot decrypt.

**Restore procedure**: restore the Postgres backup (point-in-time if you have WAL archiving), set `FACTORY_SECRETS_MASTER_KEY` and the other secrets from your offline copy, start the process. Boot reconciliation re-enqueues any `running` row whose lease expired while you were down — executions interrupted by the outage relay automatically. `waiting_user` sessions survive untouched: the pending question is in the transcript and is shown again.

## 5. Tuning constants

All timings are **config constants read from the environment, never hardcoded** (decision D9). An unreadable or non-positive value falls back to the default with a warning — a bad tuning never prevents boot. Defaults below are the ones in the code.

| Env var | Default | What it does | Failure mode if mis-set |
| --- | --- | --- | --- |
| `FACTORY_LEASE_TTL_SECS` | 30 | Lease deadline after the last heartbeat. A `running` row whose lease lapses is provably orphaned and can be handed over. | Too low: false orphans — handovers mid-execution burn `replay_attempts` and can end in `session.replay_exhausted`. Too high: slow crash→relay recovery. |
| `FACTORY_LEASE_HEARTBEAT_SECS` | 5 | How often the lease is renewed during an execution (provider streaming included, background task). | Too close to the TTL: one slow DB round trip lets the lease lapse mid-execution. Keep it well inside the TTL. |
| `FACTORY_WORKER_VT_SECS` | 15 | pgmq visibility timeout of the worker read: how long a dequeued job is hidden from other workers. Redelivery mechanism only — the **DB lease is the single arbiter** against double execution. | Too low: the job becomes visible again while running (the claim refuses the fresh lease, so no double execution — just extra reads). Bounds the crash→relay delay together with the TTL. |
| `FACTORY_WORKER_VT_HEARTBEAT_SECS` | 5 | How often the in-flight job's visibility is renewed while its execution runs. | Too close to the VT: the job redelivers mid-execution (same non-correctness consequence as above). |
| `FACTORY_WORKER_POLL_MS` | 200 | How long the loop waits before polling an empty queue again. | Mostly latency on an idle queue; raise it to save round trips on a quiet instance. |
| `FACTORY_MAX_REPLAYS` | 3 | Poison pill: the most replays **one execution** survives before the session is failed with `session.replay_exhausted`. The budget is **per execution** — `replay_attempts` resets at each arm (a new `execution_id`), it is not a lifetime session counter. | Too low: a session behind a flaky worker fails instead of relaying. Too high: a genuinely poisoned execution relays for a long time before failing. |

**How to tune from the logs.** The `events` table (append-only, partitioned by month) is the metric — **no separate counters, we sum the log** (D9). The execution lifecycle logs `session/queued`, `session/dequeued`, `session/started`, `session/finished`, `session/recovering` with database timestamps (`now()`, so clock skew between hosts cannot distort them):

- **Queue wait** = `dequeued` − `queued`: the saturation metric and the autoscaling signal (section 3).
- **Execution duration** = `finished` − `started`: look at **p50/p95/p99** to tune the lease TTL, heartbeat and visibility timeout.

```sql
-- queue wait p50/p95/p99 over the last 7 days (dequeued - queued, per wake)
WITH waits AS (
  SELECT EXTRACT(EPOCH FROM (MIN(d.created_at) - q.created_at)) AS wait_s
  FROM events q
  JOIN events d ON d.session_id = q.session_id
               AND d.category = 'session' AND d.type = 'dequeued'
               AND d.created_at >= q.created_at
  WHERE q.category = 'session' AND q.type = 'queued'
    AND q.created_at > now() - interval '7 days'
  GROUP BY q.session_id, q.created_at
)
SELECT percentile_cont(0.50) WITHIN GROUP (ORDER BY wait_s) AS p50,
       percentile_cont(0.95) WITHIN GROUP (ORDER BY wait_s) AS p95,
       percentile_cont(0.99) WITHIN GROUP (ORDER BY wait_s) AS p99
FROM waits;
```

The same shape with `started`/`finished` gives the execution-duration percentiles; count `session/recovering` rows to see how often crashes actually triggered a boot replay.

**When to raise the lease TTL**: when executions are legitimately long — an agent waiting on a CI run, polling a connector, holding a `waiting_user` question open — set the TTL above the p99 execution duration *of the idle gaps*, not of the whole execution (the heartbeat renews during activity; the TTL only matters when the worker stops beating). **When the crash→relay delay matters**: the worst-case bound is ≈ max(VT, TTL) ≈ **15–30 s** with the defaults. The optional **janitor** task (polls expired leases and forces immediate redelivery) is explicitly **deferred** — it exists as an option to add only if your logs show that bound often exceeded enough to matter.

## 6. Operational behaviors (what you and your users experience)

- **Deploys are graceful, not failures.** On SIGTERM (or `ctrl_c`) the worker stops dequeuing, then **releases every lease it holds** — `lease_expires_at = now()` on the row and `set_vt = 0` on the held message, both fenced by `execution_id` + `lease_owner` — and signals each held execution through the aborts registry so it stops at its next stream boundary without writing an outcome. The redelivered job claims the expired lease and **relays** the execution almost instantly. Users see a brief interruption plus an automatic resume, never a `failed`. The interrupted execution's late `finish` is fenced (below) and its job stays queued until the relay consumes it.
- **Crash recovery is automatic.** At boot, reconciliation re-enqueues every orphaned `running` row (expired or absent lease, existence-checked against the queue so no duplicate). During runtime, recovery comes from lease expiry (~TTL) and pgmq redelivery (visibility timeout). A relay keeps the **same `execution_id`** — it continues the execution, it is not a new one — and replay triggers **only on infra interruption** (crash, deploy), never on self-failed executions.
- **Finish is fenced by execution AND owner.** `UPDATE ... WHERE status = 'running' AND execution_id = $my_exec AND lease_owner = $my_owner` (PR #61 judgment call, owner-validated): because a relay keeps the same `execution_id`, the **owner fence** is what excludes the dead incarnation — a late finish from a dead worker can never overwrite the relay's outcome, and a late `done` can never overwrite a `cancelled` written by a stop.
- **Poison pill.** After `FACTORY_MAX_REPLAYS` relays of one execution (budget per execution, resetting at each arm), the claim fails the session with error code **`session.replay_exhausted`** — fail-fast at claim time, no extra queue cycle. The user sees it via the WS fan-out, mapped to an i18n string in the desktop (`errors.session.replay_exhausted`). Replays are expected to be marginal — workers are not supposed to crash; if they do, that is the bug to fix, not a tuning problem.
- **Stop is authoritative even when a notify is missed.** `POST /stop` writes the guarded `cancelled` status and sends a NOTIFY on `factory_stop` **in the same transaction**; the worker holding the lease LISTENs and aborts the open provider stream. A worker that misses the notification still stops at its next tool boundary, because the `cancelled` write is guarded and authoritative — a missed notify costs latency, not correctness. A stop deliberately bypasses the execution fence: it is the user's override.
- **`waiting_user` survives restarts.** The pending call is in the transcript: the question is re-rendered from the session and the answer resumes it. Nothing to re-ask, nothing lost.

## 7. Known limitations / deferred items

- **LISTEN/NOTIFY is at-most-once per connection** — Postgres drops notifications sent while a listener is disconnected (each listener runs under a supervisor that reconnects after a fixed 1 s delay). Mitigations, by design: the `cancelled` status write is authoritative (section 6), and a missed WS event is recovered by the client's **GET-resync on reconnect**. A missed notify costs latency, never correctness.
- **Solo pays one local Postgres round trip per event** — solo and split run the single identical code path (every wake, stop and WS event goes through Postgres, even in one process). A fast path could be reintroduced later **only if the logs ever show it matters**.
- **The janitor task is deferred** (section 5): added only if logs show the ~15–30 s crash→relay bound often exceeded.
- **NOTIFY payloads are strictly under 8000 bytes** (the Postgres hard limit) by construction: `session_updated` and message events travel as small **id hints** — the listener fetches the row from the database, which also coalesces bursts to the latest state — and a `session_delta` frame (streamed text, never in the DB) is **split into as many frames as needed on char boundaries** so each serialized frame fits.

## 8. Rolling deployments (zero downtime, hosted)

**Prerequisites**: at least **two `api` replicas behind a load balancer** that health-checks `GET /api/v1/health`, plus a separate worker group. With a single process (solo), an update means a few seconds of downtime — that is physical, not tunable; boot replay and redelivery recover executions automatically (~30 s, section 6).

**Procedure, per replica**: start the new-version replica → wait for `/api/v1/health` to return 200 → the load balancer shifts traffic to it → send SIGTERM to the old replica → repeat for the next one. Users connected over WS to the stopped replica reconnect and **resync via GET**; in-flight HTTP requests on the stopped replica are dropped and retried by the client.

**Workers** deploy the same way: SIGTERM triggers the graceful release (section 6) — held leases are zeroed and held messages made immediately visible, so another worker relays each execution almost instantly. A hard kill instead recovers via redelivery + lease expiry (~15–45 s).

**Database**: use managed Postgres with HA (automatic failover standby) in hosted deployments; self-hosters own their database availability (section 4).

**Known caveat**: message POST has no idempotency key today (the id is server-generated) — a client that blindly retries after a lost response can duplicate a message. If that ever matters, the fix is a client-generated message id plus a unique constraint.
