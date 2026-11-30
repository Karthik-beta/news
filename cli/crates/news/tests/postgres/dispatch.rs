//! Dispatch against PostgreSQL: concurrency, crash recovery, snoozes, unique keys, retries,
//! pool pauses and schedules (Bureau §5.4, §5.6).

use super::fixture::Fixture;
use news_core::job::{ErrorClass, JobFailure};
use news_dispatch::queue::{self, NewJob};
use news_dispatch::schedule;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const LEASE: Duration = Duration::from_secs(60);

async fn enqueue(f: &Fixture, kind: &str, pool: &str) -> i64 {
    queue::enqueue(&f.pool, &NewJob::new(kind).pool(pool))
        .await
        .unwrap()
        .job_id
}

async fn state_of(f: &Fixture, job_id: i64) -> queue::Job {
    queue::get(&f.pool, job_id).await.unwrap()
}

/// Make every waiting job ready now (tests do not wait out backoffs or snoozes).
async fn make_ready(f: &Fixture) {
    sqlx::query("update jobs set run_after = now() - interval '1 second' where state <> 'running'")
        .execute(&f.pool)
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn eight_workers_and_200_jobs_never_exceed_max_running_and_never_double_claim() {
    let f = Fixture::migrated().await;
    // 200 jobs across the three work pools (max_running 6, 2, 1).
    let pools = [("net", 6usize), ("cpu", 2), ("docling", 1)];
    for i in 0..200 {
        let (pool, _) = pools[i % 3];
        queue::enqueue(
            &f.pool,
            &NewJob::new("test.job").pool(pool).args(json!({"i": i})),
        )
        .await
        .unwrap();
    }
    let limits: HashMap<&str, usize> = pools.into_iter().collect();
    let claimed: Arc<Mutex<HashSet<i64>>> = Arc::default();
    let holding: Arc<HashMap<&str, AtomicUsize>> = Arc::new(
        pools
            .iter()
            .map(|(p, _)| (*p, AtomicUsize::new(0)))
            .collect(),
    );
    let peak: Arc<Mutex<HashMap<String, usize>>> = Arc::default();
    let done = Arc::new(AtomicUsize::new(0));
    let stop = Arc::new(AtomicBool::new(false));

    // A monitor samples the database's own running counts while the workers run.
    let monitor = {
        let pool = f.pool(1).await;
        let stop = stop.clone();
        let peak = peak.clone();
        tokio::spawn(async move {
            while !stop.load(Ordering::SeqCst) {
                let rows: Vec<(String, i64)> = sqlx::query_as(
                    "select pool, count(*) from jobs where state = 'running' group by pool",
                )
                .fetch_all(&pool)
                .await
                .unwrap();
                {
                    let mut p = peak.lock().unwrap();
                    for (pool, n) in rows {
                        let e = p.entry(pool).or_default();
                        *e = (*e).max(usize::try_from(n).unwrap());
                    }
                }
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        })
    };

    let mut workers = Vec::new();
    for w in 0..8 {
        let db = f.pool(2).await;
        let claimed = claimed.clone();
        let holding = holding.clone();
        let limits = limits.clone();
        let done = done.clone();
        workers.push(tokio::spawn(async move {
            let name = format!("w{w}");
            let mut idle_rounds = 0;
            while done.load(Ordering::SeqCst) < 200 && idle_rounds < 2000 {
                let mut got_any = false;
                for (pool, _) in [("net", 6), ("cpu", 2), ("docling", 1)]
                    .iter()
                    .cycle()
                    .skip(w % 3)
                    .take(3)
                {
                    let c = queue::claim(&db, pool, 4, LEASE, &name).await.unwrap();
                    for job in c.jobs {
                        got_any = true;
                        assert!(
                            claimed.lock().unwrap().insert(job.job_id),
                            "job {} claimed twice",
                            job.job_id
                        );
                        assert_eq!(job.attempt, 1);
                        let now = holding[pool].fetch_add(1, Ordering::SeqCst) + 1;
                        assert!(
                            now <= limits[pool],
                            "{pool}: {now} running > {}",
                            limits[pool]
                        );
                        tokio::time::sleep(Duration::from_millis(1 + (job.job_id as u64 % 4)))
                            .await;
                        holding[pool].fetch_sub(1, Ordering::SeqCst);
                        queue::complete(&db, job.job_id, job.lease(&name), &json!({"ok": true}))
                            .await
                            .unwrap();
                        done.fetch_add(1, Ordering::SeqCst);
                    }
                }
                if !got_any {
                    idle_rounds += 1;
                    tokio::task::yield_now().await;
                }
            }
        }));
    }
    for w in workers {
        w.await.unwrap();
    }
    stop.store(true, Ordering::SeqCst);
    monitor.await.unwrap();

    assert_eq!(done.load(Ordering::SeqCst), 200);
    assert_eq!(claimed.lock().unwrap().len(), 200);
    assert_eq!(
        f.scalar_i64("select count(*) from jobs where state = 'completed' and attempt = 1")
            .await,
        200
    );
    for (pool, n) in peak.lock().unwrap().iter() {
        assert!(
            *n <= limits[pool.as_str()],
            "{pool}: database saw {n} running"
        );
    }
}

/// Docling is heavy: with many workers racing for `doc.parse_docling` jobs, never two run at once.
#[tokio::test(flavor = "multi_thread", worker_threads = 6)]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn docling_jobs_never_overlap() {
    let f = Fixture::migrated().await;
    for i in 0..12 {
        queue::enqueue(
            &f.pool,
            &NewJob::new("doc.parse_docling")
                .pool("docling")
                .args(json!({"i": i})),
        )
        .await
        .unwrap();
    }
    let running = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    let done = Arc::new(AtomicUsize::new(0));
    let mut workers = Vec::new();
    for w in 0..6 {
        let (db, running, peak, done) =
            (f.pool(2).await, running.clone(), peak.clone(), done.clone());
        workers.push(tokio::spawn(async move {
            let name = format!("w{w}");
            let mut idle = 0;
            while done.load(Ordering::SeqCst) < 12 && idle < 2000 {
                let c = queue::claim(&db, "docling", 4, LEASE, &name).await.unwrap();
                idle += usize::from(c.jobs.is_empty());
                for job in c.jobs {
                    let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                    peak.fetch_max(now, Ordering::SeqCst);
                    tokio::time::sleep(Duration::from_millis(15)).await;
                    running.fetch_sub(1, Ordering::SeqCst);
                    queue::complete(&db, job.job_id, job.lease(&name), &json!({"ok": true}))
                        .await
                        .unwrap();
                    done.fetch_add(1, Ordering::SeqCst);
                }
                tokio::task::yield_now().await;
            }
        }));
    }
    for w in workers {
        w.await.unwrap();
    }
    assert_eq!(done.load(Ordering::SeqCst), 12);
    assert_eq!(
        peak.load(Ordering::SeqCst),
        1,
        "two docling jobs overlapped"
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn a_killed_workers_job_returns_to_retryable_through_the_rescuer() {
    let f = Fixture::migrated().await;
    let id = enqueue(&f, "doc.parse_docling", "docling").await;
    // A worker process claims with a 1-second lease and dies without a heartbeat or an outcome.
    let (env, code, _, _) = f.call(&[
        "jobs",
        "claim",
        "--pool",
        "docling",
        "--worker",
        "doomed",
        "--lease-seconds",
        "1",
    ]);
    assert_eq!(code, 0, "{env}");
    assert_eq!(env["data"]["items"][0]["job_id"], id);
    assert_eq!(state_of(&f, id).await.state, "running");
    // While the lease holds, the rescuer leaves it alone and nobody else can claim it.
    assert!(queue::rescue(&f.pool).await.unwrap().retryable.is_empty());
    assert!(
        queue::claim(&f.pool, "docling", 1, LEASE, "other")
            .await
            .unwrap()
            .jobs
            .is_empty()
    );

    tokio::time::sleep(Duration::from_millis(1500)).await;
    // A second worker starts: its first maintenance pass runs the rescuer. It runs only `net`, so it
    // does not pick the rescued docling job up again.
    let mut opts = news_dispatch::worker::WorkOptions::new(vec!["net".into()], "second");
    opts.once = true;
    let report = news_dispatch::worker::run(
        f.pool.clone(),
        opts,
        news::registry::resolve,
        std::future::pending(),
    )
    .await
    .unwrap();
    assert_eq!(report.rescued, 1, "{report:?}");
    let job = state_of(&f, id).await;
    assert_eq!(job.state, "retryable");
    assert_eq!(job.attempt, 1);
    assert_eq!(job.locked_by, None);
    assert_eq!(job.lease_until, None);
    assert_eq!(job.errors[0]["class"], "transient");
    assert!(
        job.errors[0]["message"]
            .as_str()
            .unwrap()
            .contains("lease expired (worker doomed")
    );
    // It can be claimed again, as attempt 2.
    let again = queue::claim(&f.pool, "docling", 1, LEASE, "next")
        .await
        .unwrap();
    assert_eq!(again.jobs[0].job_id, id);
    assert_eq!(again.jobs[0].attempt, 2);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn the_rescuer_discards_a_stuck_job_with_no_attempts_left_and_runs_once_at_a_time() {
    let f = Fixture::migrated().await;
    let id = queue::enqueue(&f.pool, &NewJob::new("doc.fetch").max_attempts(1))
        .await
        .unwrap()
        .job_id;
    queue::claim(&f.pool, "net", 1, Duration::from_millis(10), "w")
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    // Another session holding advisory lock (42, this schema) keeps this rescuer out.
    let mut holder = f.pool.acquire().await.unwrap();
    sqlx::query("select pg_advisory_lock(42, hashtext(current_schema()))")
        .execute(&mut *holder)
        .await
        .unwrap();
    assert!(!queue::rescue(&f.pool).await.unwrap().ran);
    sqlx::query("select pg_advisory_unlock(42, hashtext(current_schema()))")
        .execute(&mut *holder)
        .await
        .unwrap();
    drop(holder);
    let r = queue::rescue(&f.pool).await.unwrap();
    assert!(r.ran);
    assert_eq!(r.discarded, vec![id]);
    let job = state_of(&f, id).await;
    assert_eq!(job.state, "discarded");
    assert!(job.finished_at.is_some());
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn a_rate_limited_snooze_leaves_the_attempt_unchanged() {
    let f = Fixture::migrated().await;
    let id = enqueue(&f, "doc.fetch", "net").await;
    assert_eq!(state_of(&f, id).await.attempt, 0);
    let (env, code, _, _) = f.call(&["jobs", "claim", "--pool", "net", "--worker", "w1"]);
    assert_eq!(code, 0);
    assert_eq!(state_of(&f, id).await.attempt, 1);
    let lease = env["data"]["items"][0]["lease_id"]
        .as_str()
        .unwrap()
        .to_owned();

    let id_s = id.to_string();
    let (env, code, _, _) = f.call(&[
        "jobs",
        "fail",
        &id_s,
        "--class",
        "rate_limited",
        "--message",
        "429 Too Many Requests",
        "--retry-after",
        "30",
        "--worker",
        "w1",
        "--lease",
        &lease,
    ]);
    assert_eq!(code, 0, "{env}");
    assert_eq!(env["data"]["state"], "snoozed");
    let job = state_of(&f, id).await;
    assert_eq!(job.state, "snoozed");
    assert_eq!(job.attempt, 0, "a snooze must not spend an attempt");
    assert_eq!(job.snoozes, 1);
    let wait = job.run_after - chrono::Utc::now();
    assert!(
        wait > chrono::Duration::seconds(25) && wait <= chrono::Duration::seconds(31),
        "{wait}"
    );
    // Not claimable before its time; claimable after, as attempt 1 again.
    assert!(
        queue::claim(&f.pool, "net", 1, LEASE, "w2")
            .await
            .unwrap()
            .jobs
            .is_empty()
    );
    make_ready(&f).await;
    let mut held = queue::claim(&f.pool, "net", 1, LEASE, "w2")
        .await
        .unwrap()
        .jobs
        .remove(0);
    assert_eq!(held.attempt, 1);
    // Snoozing many times never discards the job.
    for _ in 0..10 {
        queue::fail(
            &f.pool,
            id,
            held.lease("w2"),
            &JobFailure::new(ErrorClass::RateLimited, "429"),
        )
        .await
        .unwrap();
        make_ready(&f).await;
        held = queue::claim(&f.pool, "net", 1, LEASE, "w2")
            .await
            .unwrap()
            .jobs
            .remove(0);
    }
    let job = state_of(&f, id).await;
    assert_eq!(
        (job.state.as_str(), job.attempt, job.snoozes),
        ("running", 1, 11)
    );
    assert_eq!(
        job.errors.as_array().unwrap().len(),
        5,
        "only the last five errors are kept"
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn re_enqueueing_a_live_unique_key_returns_the_existing_job_id() {
    let f = Fixture::migrated().await;
    let job = NewJob::new("doc.parse").unique_key("doc.parse:abc123:sec@1");
    let first = queue::enqueue(&f.pool, &job).await.unwrap();
    assert!(!first.existing);
    let second = queue::enqueue(&f.pool, &job).await.unwrap();
    assert_eq!(second.job_id, first.job_id);
    assert!(second.existing);

    // Concurrent enqueues of one key all get the same id.
    let mut handles = Vec::new();
    for _ in 0..8 {
        let pool = f.pool(1).await;
        let job = NewJob::new("doc.parse").unique_key("doc.parse:race:1");
        handles.push(tokio::spawn(async move {
            queue::enqueue(&pool, &job).await.unwrap().job_id
        }));
    }
    let mut ids = HashSet::new();
    for h in handles {
        ids.insert(h.await.unwrap());
    }
    assert_eq!(ids.len(), 1);

    // Running is still live; once completed, the key is free again.
    let c = queue::claim(&f.pool, "cpu", 1, LEASE, "w").await.unwrap();
    assert_eq!(c.jobs[0].job_id, first.job_id);
    assert_eq!(
        queue::enqueue(&f.pool, &job).await.unwrap().job_id,
        first.job_id
    );
    queue::complete(&f.pool, first.job_id, c.jobs[0].lease("w"), &json!({}))
        .await
        .unwrap();
    let third = queue::enqueue(&f.pool, &job).await.unwrap();
    assert!(!third.existing);
    assert_ne!(third.job_id, first.job_id);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn transient_failures_back_off_then_discard_when_attempts_run_out() {
    let f = Fixture::migrated().await;
    let id = queue::enqueue(&f.pool, &NewJob::new("doc.fetch").max_attempts(3))
        .await
        .unwrap()
        .job_id;
    for attempt in 1..=3 {
        make_ready(&f).await;
        let c = queue::claim(&f.pool, "net", 1, LEASE, "w").await.unwrap();
        assert_eq!(c.jobs[0].attempt, attempt);
        let failed = queue::fail(
            &f.pool,
            id,
            c.jobs[0].lease("w"),
            &JobFailure::new(ErrorClass::Transient, "timeout"),
        )
        .await
        .unwrap();
        if attempt < 3 {
            assert_eq!(failed.state, "retryable");
            let ceiling = news_dispatch::backoff::ceiling(attempt);
            let wait = (failed.run_after - chrono::Utc::now())
                .to_std()
                .unwrap_or_default();
            assert!(
                wait <= ceiling,
                "attempt {attempt}: waited {wait:?} > {ceiling:?}"
            );
        } else {
            assert_eq!(failed.state, "discarded");
        }
    }
    let job = state_of(&f, id).await;
    assert_eq!(job.error_class.as_deref(), Some("transient"));
    assert_eq!(job.errors.as_array().unwrap().len(), 3);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn permanent_classes_go_straight_to_the_dead_list_and_retry_brings_them_back() {
    let f = Fixture::migrated().await;
    let mut ids = Vec::new();
    for i in 0..3 {
        let id = enqueue(&f, "doc.parse", "cpu").await;
        let c = queue::claim(&f.pool, "cpu", 1, LEASE, "w").await.unwrap();
        queue::fail(
            &f.pool,
            id,
            c.jobs[0].lease("w"),
            &JobFailure::new(ErrorClass::InvalidData, format!("unknown unit in row {i}")),
        )
        .await
        .unwrap();
        ids.push(id);
    }
    let (env, code, _, _) = f.call(&["jobs", "dead"]);
    assert_eq!(code, 0, "{env}");
    let groups = env["data"]["items"].as_array().unwrap();
    assert_eq!(groups.len(), 1, "one fingerprint: digits are masked");
    assert_eq!(groups[0]["error_class"], "invalid_data");
    assert_eq!(groups[0]["count"], 3);
    assert_eq!(groups[0]["fingerprint"], "unknown unit in row #");

    let (env, code, _, _) = f.call(&["jobs", "retry", "--class", "invalid_data"]);
    assert_eq!(code, 0, "{env}");
    assert_eq!(env["data"]["requeued"], json!(ids));
    for id in ids {
        let job = state_of(&f, id).await;
        assert_eq!((job.state.as_str(), job.attempt), ("available", 0));
    }
    // A running job cannot be "retried".
    let c = queue::claim(&f.pool, "cpu", 1, LEASE, "w").await.unwrap();
    let id_s = c.jobs[0].job_id.to_string();
    let (env, code, _, _) = f.call(&["jobs", "retry", &id_s]);
    assert_eq!((code, env["error"]["code"].as_str()), (4, Some("conflict")));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn retry_by_class_takes_every_dead_job_salvage_would() {
    // Dead is Salvage's definition: discarded, or cancelled after a failure, and in no live run.
    let f = Fixture::migrated().await;
    let live = uuid::Uuid::new_v4();
    sqlx::query(
        "insert into runs (run_id, short_id, preset, args, heavy, origin, settings_version, status, config, budget,
                           started_at, last_seen_at)
         values ($1, 'r_live1', 'salvage', '{}', false, 'board', 1, 'running', '{}', '{}', now(), now())",
    )
    .bind(live)
    .execute(&f.pool)
    .await
    .unwrap();
    let job = |state: &'static str,
               class: Option<&'static str>,
               errors: Value,
               run: Option<uuid::Uuid>| {
        let pool = f.pool.clone();
        async move {
            sqlx::query_scalar::<_, i64>(
                "insert into jobs (kind, pool, state, error_class, errors, run_id, finished_at)
                 values ('doc.fetch', 'net', $1, $2, $3, $4, now()) returning job_id",
            )
            .bind(state)
            .bind(class)
            .bind(errors)
            .bind(run)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    let failed = json!([{"class": "transient", "message": "db busy"}]);
    let discarded = job("discarded", Some("transient"), failed.clone(), None).await;
    // A Salvage re-run clears `error_class`: its cancel, or the discard of a leftover at the run's end,
    // leaves only the error list.
    let cancelled_after_failure = job("cancelled", None, failed.clone(), None).await;
    let leftover = job("discarded", None, failed.clone(), None).await;
    job("cancelled", Some("transient"), json!([]), None).await;
    job("discarded", Some("transient"), failed.clone(), Some(live)).await;
    job("discarded", Some("invalid_data"), failed, None).await;

    let (env, code, _, _) = f.call(&["jobs", "retry", "--class", "transient"]);
    assert_eq!(code, 0, "{env}");
    assert_eq!(
        env["data"]["requeued"],
        json!([discarded, cancelled_after_failure, leftover])
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn retrying_more_than_50_dead_jobs_is_not_a_terminal_command() {
    // Above 50 the CLI form is gated for every caller: no environment check, no way round it. Salvage's
    // approved step or a Board action requeues them (#10), through the queue operation used below.
    let f = Fixture::migrated().await;
    sqlx::query(
        "insert into jobs (kind, pool, state, error_class, finished_at)
         select 'doc.fetch', 'net', 'discarded', 'upstream_changed', now() from generate_series(1, 51)",
    )
    .execute(&f.pool)
    .await
    .unwrap();
    let (env, code, _, _) = f.call(&["jobs", "retry", "--class", "upstream_changed"]);
    assert_eq!(
        (code, env["error"]["code"].as_str()),
        (7, Some("gated")),
        "{env}"
    );
    assert_eq!(env["error"]["details"]["matched"], 51);
    assert_eq!(env["error"]["details"]["limit"], 50);
    assert_eq!(
        f.scalar_i64("select count(*) from jobs where state = 'available'")
            .await,
        0
    );
    // One job of another class leaves exactly 50 of this one: still a plain W-tier retry.
    sqlx::query(
        "update jobs set error_class = 'invalid_data'
          where job_id = (select min(job_id) from jobs)",
    )
    .execute(&f.pool)
    .await
    .unwrap();
    let (env, code, _, _) = f.call(&["jobs", "retry", "--class", "upstream_changed"]);
    assert_eq!(code, 0, "{env}");
    assert_eq!(env["data"]["requeued"].as_array().unwrap().len(), 50);
    // The queue operation has no tier: the service decides who may call it.
    let last: i64 = f
        .scalar_i64("select job_id from jobs where state = 'discarded'")
        .await;
    queue::retry(&f.pool, last).await.unwrap();
    assert_eq!(
        f.scalar_i64("select count(*) from jobs where state = 'available'")
            .await,
        51
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn a_usage_limit_pauses_the_ai_pool_without_spending_the_attempt() {
    let f = Fixture::migrated().await;
    let a = enqueue(&f, "ai.write", "ai").await;
    enqueue(&f, "ai.write", "ai").await;
    let c = queue::claim(&f.pool, "ai", 1, LEASE, "ghost")
        .await
        .unwrap();
    assert_eq!(c.jobs[0].job_id, a);
    let failed = queue::fail(
        &f.pool,
        a,
        c.jobs[0].lease("ghost"),
        &JobFailure::new(ErrorClass::AiUsageLimit, "plan limit reached")
            .with_retry_after(Duration::from_secs(600)),
    )
    .await
    .unwrap();
    assert!(failed.pool_paused_until.is_some());
    let job = state_of(&f, a).await;
    assert_eq!((job.state.as_str(), job.attempt), ("snoozed", 0));
    // The paused pool hands out nothing, and says until when.
    let c = queue::claim(&f.pool, "ai", 3, LEASE, "ghost")
        .await
        .unwrap();
    assert!(c.jobs.is_empty());
    assert!(c.paused_until.is_some());
    // Unpausing is a Board action (no CLI form); the queue operation behind it releases the pool.
    queue::unpause(&f.pool, "ai").await.unwrap();
    assert_eq!(
        queue::claim(&f.pool, "ai", 3, LEASE, "ghost")
            .await
            .unwrap()
            .jobs
            .len(),
        1
    );
    queue::pause(
        &f.pool,
        "cpu",
        chrono::Utc::now() + chrono::Duration::hours(2),
    )
    .await
    .unwrap();
    assert!(
        queue::claim(&f.pool, "cpu", 1, LEASE, "w")
            .await
            .unwrap()
            .paused_until
            .is_some()
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn heartbeats_extend_the_lease_and_only_the_holder_finishes_the_job() {
    let f = Fixture::migrated().await;
    let id = enqueue(&f, "doc.fetch", "net").await;
    // Long enough to outlast the CLI's start-up: an expired lease is never renewed.
    let c = queue::claim(&f.pool, "net", 1, Duration::from_secs(120), "holder")
        .await
        .unwrap();
    let before = c.jobs[0].lease_until.unwrap();
    let lease = c.jobs[0].lease_id.unwrap().to_string();
    let id_s = id.to_string();
    let (env, code, _, _) = f.call(&[
        "jobs",
        "heartbeat",
        &id_s,
        "--worker",
        "holder",
        "--lease",
        &lease,
        "--lease-seconds",
        "300",
    ]);
    assert_eq!(code, 0, "{env}");
    assert!(state_of(&f, id).await.lease_until.unwrap() > before);

    let result = std::env::temp_dir().join(format!("news-result-{}-{id}.json", std::process::id()));
    std::fs::write(&result, r#"{"snapshots": 2}"#).unwrap();
    let result_s = result.to_string_lossy().into_owned();
    let (env, code, _, _) = f.call(&[
        "jobs", "complete", &id_s, "--result", &result_s, "--worker", "intruder", "--lease", &lease,
    ]);
    assert_eq!(
        (code, env["error"]["code"].as_str()),
        (4, Some("conflict")),
        "{env}"
    );
    let (env, code, _, _) = f.call(&[
        "jobs", "complete", &id_s, "--result", &result_s, "--worker", "holder", "--lease", &lease,
    ]);
    assert_eq!(code, 0, "{env}");
    let job = state_of(&f, id).await;
    assert_eq!(job.state, "completed");
    assert_eq!(job.result, Some(json!({"snapshots": 2})));
    // Finished jobs take no heartbeat.
    let holder = ["--worker", "holder", "--lease", &lease];
    let (env, code, _, _) = f.call(&[&["jobs", "heartbeat", &id_s][..], &holder].concat());
    assert_eq!((code, env["error"]["code"].as_str()), (4, Some("conflict")));
    let (env, code, _, _) = f.call(&[&["jobs", "heartbeat", "999999"][..], &holder].concat());
    assert_eq!(
        (code, env["error"]["code"].as_str()),
        (3, Some("not_found"))
    );
    let _ = std::fs::remove_file(result);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn a_schedule_that_slept_through_several_runs_fires_once() {
    let f = Fixture::migrated().await;
    sqlx::query(
        "update schedules set enabled = true, next_at = now() - interval '3 days' where schedule_id = 'calendar.sync'",
    )
    .execute(&f.pool)
    .await
    .unwrap();
    let fired = schedule::tick(&f.pool).await.unwrap().unwrap();
    assert_eq!(fired.len(), 1);
    assert!(!fired[0].existing);
    assert!(fired[0].next_at > chrono::Utc::now());
    assert_eq!(
        fired[0].next_at.format("%H:%M").to_string(),
        "06:00",
        "cron is UTC"
    );
    assert_eq!(
        f.scalar_i64("select count(*) from jobs where kind = 'calendar.sync'")
            .await,
        1
    );
    // Not due again: nothing fires.
    assert!(schedule::tick(&f.pool).await.unwrap().unwrap().is_empty());
    // Due again while the last run is still waiting: still one job (latest due run only).
    sqlx::query("update schedules set next_at = now() - interval '1 minute'")
        .execute(&f.pool)
        .await
        .unwrap();
    let fired = schedule::tick(&f.pool).await.unwrap().unwrap();
    assert!(fired.iter().all(|x| x.existing));
    assert_eq!(
        f.scalar_i64("select count(*) from jobs where kind = 'calendar.sync'")
            .await,
        1
    );
    // Disabled schedules never fire.
    assert_eq!(
        f.scalar_i64("select count(*) from jobs where kind in ('work.prune', 'traffic.pull')")
            .await,
        0
    );
}

/// Set in the child process of the sentinel test below: the schema the parent made.
const SENTINEL_CHILD: &str = "NEWS_SENTINEL_CHILD_SCHEMA";

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn the_background_pools_never_read_the_write_api_key() {
    // The sentinel test (ADR 0003, as amended by ADR 0007): a live round of the worker loop's library
    // entry point over the background pools, with the write-API key set to a sentinel in the process
    // environment. The sentinel has to be in the environment of the process that runs the loop, and
    // `set_var` is unsafe, so the test runs itself again as a child process with the variable set.
    if let Ok(schema) = std::env::var(SENTINEL_CHILD) {
        return sentinel_round(&schema).await;
    }
    let f = Fixture::migrated().await;
    for (kind, pool) in [
        ("doc.fetch", "net"),
        ("traffic.pull", "net"),
        ("doc.parse", "cpu"),
        ("doc.parse_docling", "docling"),
        ("page.publish", "publish"),
    ] {
        enqueue(&f, kind, pool).await;
    }
    let sentinel = "sentinel-write-key-9d2e41";
    let name = module_path!().split_once("::").unwrap().1;
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            &format!("{name}::the_background_pools_never_read_the_write_api_key"),
        ])
        .args(["--ignored", "--nocapture", "--test-threads=1"])
        .env(SENTINEL_CHILD, &f.schema)
        .env("NEWS_WRITE_API_KEY", sentinel)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stdout}\n{stderr}");
    assert!(
        stdout.contains("sentinel round: claimed 4, key reads 0"),
        "the child did not run the round: {stdout}"
    );
    assert!(!stdout.contains(sentinel) && !stderr.contains(sentinel));
    let errors = f
        .scalar_str("select coalesce(string_agg(errors::text, ' '), '') from jobs")
        .await;
    assert!(!errors.contains(sentinel));
    // The publish job was never touched.
    assert_eq!(
        f.scalar_str("select state from jobs where kind = 'page.publish'")
            .await,
        "available"
    );
    // The stub handlers fail as not-built bugs: discarded, never retried blindly. `traffic.pull` ran
    // through its new owner, Ticker (#16).
    assert_eq!(
        f.scalar_i64("select count(*) from jobs where state = 'discarded' and error_class = 'bug'")
            .await,
        4
    );
    assert!(
        f.scalar_str("select errors::text from jobs where kind = 'traffic.pull'")
            .await
            .contains("#16")
    );
}

/// The child half of the sentinel test: runs the loop once over the background pools, with the real
/// subsystem handlers of the binary's registry, and checks the guard's counter.
async fn sentinel_round(schema: &str) {
    // The key is in this process's environment (the test would prove nothing otherwise).
    assert!(std::env::var("NEWS_WRITE_API_KEY").is_ok_and(|v| !v.is_empty()));
    let cfg = news_store::DbConfig::new(super::fixture::url(), schema).unwrap();
    let pool = news_store::connect(&cfg, 5).await.unwrap();
    let mut opts = news_dispatch::worker::WorkOptions::background("sentinel");
    opts.once = true;
    let report =
        news_dispatch::worker::run(pool, opts, news::registry::resolve, std::future::pending())
            .await
            .unwrap();
    let reads = news_core::secrets::write_api_key_reads();
    println!(
        "sentinel round: claimed {}, key reads {reads}",
        report.claimed
    );
    assert_eq!(reads, 0);
    assert_eq!(report.claimed, 4, "{report:?}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn the_worker_runs_handlers_completes_jobs_and_turns_panics_into_bugs() {
    use news_core::job::{Handler, JobFuture, JobInput};
    fn ok(input: JobInput) -> JobFuture {
        Box::pin(async move { Ok(json!({"echo": input.args})) })
    }
    fn boom(_: JobInput) -> JobFuture {
        Box::pin(async move { panic!("handler exploded") })
    }
    fn resolve(kind: &str) -> Option<Handler> {
        match kind {
            "test.ok" => Some(ok),
            "test.boom" => Some(boom),
            _ => None,
        }
    }
    let f = Fixture::migrated().await;
    let a = queue::enqueue(
        &f.pool,
        &NewJob::new("test.ok").pool("cpu").args(json!({"x": 1})),
    )
    .await
    .unwrap()
    .job_id;
    let b = enqueue(&f, "test.boom", "cpu").await;
    let c = enqueue(&f, "test.unknown", "net").await;
    let mut opts = news_dispatch::worker::WorkOptions::new(vec!["net".into(), "cpu".into()], "t");
    opts.once = true;
    let report = news_dispatch::worker::run(f.pool.clone(), opts, resolve, std::future::pending())
        .await
        .unwrap();
    assert_eq!(
        (report.claimed, report.completed, report.failed),
        (3, 1, 2),
        "{report:?}"
    );
    assert_eq!(
        state_of(&f, a).await.result,
        Some(json!({"echo": {"x": 1}}))
    );
    let b = state_of(&f, b).await;
    assert_eq!(
        (b.state.as_str(), b.error_class.as_deref()),
        ("discarded", Some("bug"))
    );
    assert!(
        b.errors[0]["message"]
            .as_str()
            .unwrap()
            .contains("panicked")
    );
    let c = state_of(&f, c).await;
    assert!(
        c.errors[0]["message"]
            .as_str()
            .unwrap()
            .contains("no handler")
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn a_claim_rescues_expired_leases_when_no_worker_is_running() {
    let f = Fixture::migrated().await;
    let id = enqueue(&f, "doc.fetch", "net").await;
    let (env, code, _, _) = f.call(&[
        "jobs",
        "claim",
        "--pool",
        "net",
        "--worker",
        "doomed",
        "--lease-seconds",
        "1",
    ]);
    assert_eq!(code, 0, "{env}");
    assert_eq!(env["data"]["items"][0]["job_id"], id);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    // No worker runs: the next claim runs the rescuer itself and gets the job back.
    let (env, code, _, _) = f.call(&["jobs", "claim", "--pool", "net", "--worker", "next"]);
    assert_eq!(code, 0, "{env}");
    assert_eq!(env["data"]["items"][0]["job_id"], id, "{env}");
    assert_eq!(env["data"]["items"][0]["attempt"], 2);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn the_old_holder_of_a_rescued_and_reclaimed_job_cannot_finish_it() {
    let f = Fixture::migrated().await;
    let id = enqueue(&f, "doc.fetch", "net").await;
    let id_s = id.to_string();
    // The same worker name both times: only the lease id tells the two claims apart.
    let (env, _, _, _) = f.call(&[
        "jobs",
        "claim",
        "--pool",
        "net",
        "--worker",
        "w1",
        "--lease-seconds",
        "1",
    ]);
    assert_eq!(env["data"]["items"][0]["attempt"], 1, "{env}");
    let stale = env["data"]["items"][0]["lease_id"]
        .as_str()
        .unwrap()
        .to_owned();
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(queue::rescue(&f.pool).await.unwrap().retryable, vec![id]);
    let (env, _, _, _) = f.call(&["jobs", "claim", "--pool", "net", "--worker", "w1"]);
    assert_eq!(env["data"]["items"][0]["attempt"], 2, "{env}");
    let current = env["data"]["items"][0]["lease_id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(stale, current);

    let result = std::env::temp_dir().join(format!("news-stale-{}-{id}.json", std::process::id()));
    std::fs::write(&result, r#"{"stale": true}"#).unwrap();
    let result_s = result.to_string_lossy().into_owned();
    for args in [
        vec!["jobs", "complete", &id_s, "--result", &result_s],
        vec!["jobs", "heartbeat", &id_s],
        vec![
            "jobs",
            "fail",
            &id_s,
            "--class",
            "transient",
            "--message",
            "late",
        ],
    ] {
        let mut argv = args.clone();
        argv.extend(["--worker", "w1", "--lease", &stale]);
        let (env, code, _, _) = f.call(&argv);
        assert_eq!(
            (code, env["error"]["code"].as_str()),
            (4, Some("conflict")),
            "{argv:?}: {env}"
        );
    }
    // Without --worker or --lease the CLI refuses before touching the job.
    let (env, code, _, _) = f.call(&["jobs", "complete", &id_s, "--result", &result_s]);
    assert_eq!(
        (code, env["error"]["code"].as_str()),
        (2, Some("usage")),
        "{env}"
    );
    assert_eq!(state_of(&f, id).await.state, "running");
    let (env, code, _, _) = f.call(&[
        "jobs", "complete", &id_s, "--result", &result_s, "--worker", "w1", "--lease", &current,
    ]);
    assert_eq!(code, 0, "{env}");
    assert_eq!(state_of(&f, id).await.result, Some(json!({"stale": true})));
    let _ = std::fs::remove_file(result);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn a_registered_kind_only_runs_in_its_own_pool() {
    let f = Fixture::migrated().await;
    let err = queue::enqueue(&f.pool, &NewJob::new("page.publish").pool("net"))
        .await
        .unwrap_err();
    assert_eq!(err.code, news_core::ErrorCode::Usage, "{err:?}");
    assert!(err.message.contains("publish"), "{}", err.message);
    // A row that got into the wrong pool anyway (raw SQL) is refused by the worker, never run.
    let id: i64 = sqlx::query_scalar(
        "insert into jobs (kind, pool) values ('page.publish', 'net') returning job_id",
    )
    .fetch_one(&f.pool)
    .await
    .unwrap();
    static RAN: AtomicBool = AtomicBool::new(false);
    fn publish(_: news_core::job::JobInput) -> news_core::job::JobFuture {
        RAN.store(true, Ordering::SeqCst);
        Box::pin(async move { Ok(json!({})) })
    }
    fn resolve(_: &str) -> Option<news_core::job::Handler> {
        Some(publish)
    }
    let mut opts = news_dispatch::worker::WorkOptions::new(vec!["net".into()], "t");
    opts.once = true;
    let report = news_dispatch::worker::run(f.pool.clone(), opts, resolve, std::future::pending())
        .await
        .unwrap();
    assert_eq!((report.claimed, report.failed), (1, 1), "{report:?}");
    assert!(!RAN.load(Ordering::SeqCst), "the handler must not run");
    let job = state_of(&f, id).await;
    assert_eq!(
        (job.state.as_str(), job.error_class.as_deref()),
        ("discarded", Some("bug"))
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn a_bad_cron_row_is_disabled_and_the_other_schedules_still_fire() {
    let f = Fixture::migrated().await;
    sqlx::query(
        "insert into schedules (schedule_id, kind, pool, cron, next_at, enabled)
         values ('broken', 'doc.fetch', 'net', 'not a cron', now() - interval '1 minute', true)",
    )
    .execute(&f.pool)
    .await
    .unwrap();
    sqlx::query(
        "update schedules set enabled = true, next_at = now() - interval '1 minute' where schedule_id = 'calendar.sync'",
    )
    .execute(&f.pool)
    .await
    .unwrap();
    let fired = schedule::tick(&f.pool).await.unwrap().unwrap();
    assert_eq!(
        fired
            .iter()
            .map(|x| x.schedule_id.as_str())
            .collect::<Vec<_>>(),
        ["calendar.sync"]
    );
    assert_eq!(
        f.scalar_str("select enabled::text from schedules where schedule_id = 'broken'")
            .await,
        "false"
    );
    assert!(
        f.scalar_str("select note from schedules where schedule_id = 'broken'")
            .await
            .starts_with("disabled: invalid cron")
    );
    // Writes are checked: a bad cron or the wrong pool never reaches the table.
    let bad = schedule::NewSchedule::new("x", "doc.fetch", "nonsense");
    assert_eq!(
        schedule::upsert(&f.pool, &bad).await.unwrap_err().code,
        news_core::ErrorCode::ValidationFailed
    );
    let wrong_pool = schedule::NewSchedule::new("y", "doc.fetch", "0 * * * *").pool("cpu");
    assert_eq!(
        schedule::upsert(&f.pool, &wrong_pool)
            .await
            .unwrap_err()
            .code,
        news_core::ErrorCode::Usage
    );
    let ok = schedule::NewSchedule::new("z", "doc.fetch", "0 * * * *");
    let next = schedule::upsert(&f.pool, &ok).await.unwrap();
    assert!(next > chrono::Utc::now());
    assert_eq!(
        f.scalar_str("select pool from schedules where schedule_id = 'z'")
            .await,
        "net"
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn a_heartbeat_marks_the_jobs_run_as_seen() {
    let f = Fixture::migrated().await;
    let run_id = uuid::Uuid::new_v4();
    sqlx::query(
        "insert into runs (run_id, short_id, preset, args, heavy, origin, settings_version, status, config, budget,
                           started_at, last_seen_at)
         values ($1, 'r_test1', 'edition', '{}', false, 'board', 1, 'running', '{}', '{}',
                 now() - interval '2 hours', now() - interval '1 hour')",
    )
    .bind(run_id)
    .execute(&f.pool)
    .await
    .unwrap();
    let id = queue::enqueue(
        &f.pool,
        &NewJob {
            run_id: Some(run_id),
            ..NewJob::new("doc.fetch")
        },
    )
    .await
    .unwrap()
    .job_id;
    let (env, _, _, _) = f.call(&["jobs", "claim", "--pool", "net", "--worker", "w"]);
    assert_eq!(env["data"]["items"][0]["job_id"], id, "{env}");
    let lease = env["data"]["items"][0]["lease_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let id_s = id.to_string();
    let (env, code, _, _) = f.call(&[
        "jobs",
        "heartbeat",
        &id_s,
        "--worker",
        "w",
        "--lease",
        &lease,
    ]);
    assert_eq!(code, 0, "{env}");
    assert_eq!(
        f.scalar_i64(&format!(
            "select count(*) from runs where run_id = '{run_id}' and last_seen_at > now() - interval '1 minute'"
        ))
        .await,
        1
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn a_claim_that_waited_for_the_pool_lock_still_gets_its_full_lease() {
    let f = Fixture::migrated().await;
    let id = enqueue(&f, "doc.fetch", "net").await;
    // Another claimer holds the pool row; this claim waits two seconds for it with a three-second lease.
    let mut tx = f.pool.begin().await.unwrap();
    sqlx::query("select pool from pools where pool = 'net' for update")
        .execute(&mut *tx)
        .await
        .unwrap();
    let waiter = {
        let db = f.pool(2).await;
        tokio::spawn(async move {
            queue::claim(&db, "net", 1, Duration::from_secs(3), "waiter")
                .await
                .unwrap()
        })
    };
    tokio::time::sleep(Duration::from_secs(2)).await;
    tx.commit().await.unwrap();
    let claimed = waiter.await.unwrap();
    assert_eq!(claimed.jobs[0].job_id, id);
    // The lease runs from when the claim got the lock, not from when its transaction began.
    let left = f
        .scalar_i64(&format!(
            "select (extract(epoch from lease_until - clock_timestamp()) * 1000)::bigint from jobs where job_id = {id}"
        ))
        .await;
    assert!(left > 2000, "only {left} ms of a 3 s lease left");
}

/// The old lease is refused by heartbeat, complete and fail, and the job stays with the new holder.
async fn assert_stale(f: &Fixture, old: &queue::Job, worker: &str) {
    let id = old.job_id;
    let errs = [
        queue::heartbeat(&f.pool, id, old.lease(worker), LEASE)
            .await
            .map(|_| ())
            .unwrap_err(),
        queue::complete(&f.pool, id, old.lease(worker), &json!({"stale": true}))
            .await
            .unwrap_err(),
        queue::fail(
            &f.pool,
            id,
            old.lease(worker),
            &JobFailure::new(ErrorClass::Transient, "late"),
        )
        .await
        .map(|_| ())
        .unwrap_err(),
    ];
    for e in errs {
        assert_eq!(e.code, news_core::ErrorCode::Conflict, "{e}");
    }
    let job = state_of(f, id).await;
    assert_eq!((job.state.as_str(), job.result), ("running", None));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn a_lease_is_not_reused_after_a_discard_and_retry_under_the_same_worker() {
    let f = Fixture::migrated().await;
    let id = queue::enqueue(&f.pool, &NewJob::new("doc.fetch").max_attempts(1))
        .await
        .unwrap()
        .job_id;
    let first = queue::claim(&f.pool, "net", 1, Duration::from_millis(10), "w")
        .await
        .unwrap()
        .jobs
        .remove(0);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(queue::rescue(&f.pool).await.unwrap().discarded, vec![id]);
    queue::retry(&f.pool, id).await.unwrap();
    let second = queue::claim(&f.pool, "net", 1, LEASE, "w")
        .await
        .unwrap()
        .jobs
        .remove(0);
    // Same job, same worker, same attempt number: only the lease tells the two claims apart.
    assert_eq!((second.job_id, second.attempt), (id, first.attempt));
    assert_stale(&f, &first, "w").await;
    queue::complete(&f.pool, id, second.lease("w"), &json!({}))
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn a_lease_is_not_reused_after_a_snooze_under_the_same_worker() {
    let f = Fixture::migrated().await;
    let id = enqueue(&f, "doc.fetch", "net").await;
    let first = queue::claim(&f.pool, "net", 1, LEASE, "w")
        .await
        .unwrap()
        .jobs
        .remove(0);
    queue::fail(
        &f.pool,
        id,
        first.lease("w"),
        &JobFailure::new(ErrorClass::RateLimited, "429"),
    )
    .await
    .unwrap();
    make_ready(&f).await;
    let second = queue::claim(&f.pool, "net", 1, LEASE, "w")
        .await
        .unwrap()
        .jobs
        .remove(0);
    assert_eq!((second.job_id, second.attempt), (id, first.attempt));
    assert_stale(&f, &first, "w").await;
    queue::complete(&f.pool, id, second.lease("w"), &json!({}))
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn a_handler_that_panics_before_returning_its_future_is_a_bug_failure() {
    use news_core::job::{Handler, JobFuture, JobInput};
    fn early(_: JobInput) -> JobFuture {
        panic!("handler exploded before its future")
    }
    fn resolve(_: &str) -> Option<Handler> {
        Some(early)
    }
    let f = Fixture::migrated().await;
    let id = enqueue(&f, "test.early", "cpu").await;
    let mut opts = news_dispatch::worker::WorkOptions::new(vec!["cpu".into()], "t");
    opts.once = true;
    let report = news_dispatch::worker::run(f.pool.clone(), opts, resolve, std::future::pending())
        .await
        .unwrap();
    assert_eq!((report.failed, report.lost), (1, 0), "{report:?}");
    let job = state_of(&f, id).await;
    assert_eq!(
        (job.state.as_str(), job.error_class.as_deref()),
        ("discarded", Some("bug"))
    );
    assert!(
        job.errors[0]["message"]
            .as_str()
            .unwrap()
            .contains("panicked")
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn a_handler_whose_lease_is_revoked_mid_run_is_fenced_off_its_next_write() {
    use news_core::job::{Handler, JobFuture, JobInput};
    use tokio::sync::Notify;
    static STARTED: Notify = Notify::const_new();
    static REVOKED: Notify = Notify::const_new();
    static WRITES: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    static FENCED: AtomicBool = AtomicBool::new(false);
    fn fenced(input: JobInput) -> JobFuture {
        Box::pin(async move {
            // Every external write is preceded by ensure_lease().
            input.lease.ensure_lease().await?;
            WRITES.lock().unwrap().push("before");
            STARTED.notify_one();
            REVOKED.notified().await;
            if let Err(e) = input.lease.ensure_lease().await {
                FENCED.store(true, Ordering::SeqCst);
                return Err(e);
            }
            WRITES.lock().unwrap().push("after");
            Ok(json!({}))
        })
    }
    fn resolve(_: &str) -> Option<Handler> {
        Some(fenced)
    }
    let f = Fixture::migrated().await;
    let id = enqueue(&f, "test.fenced", "cpu").await;
    let mut opts = news_dispatch::worker::WorkOptions::new(vec!["cpu".into()], "t");
    opts.once = true;
    let worker = tokio::spawn(news_dispatch::worker::run(
        f.pool.clone(),
        opts,
        resolve,
        std::future::pending(),
    ));
    STARTED.notified().await;
    // The lease expires and the rescuer takes the job back while the handler is mid-run.
    sqlx::query("update jobs set lease_until = now() - interval '1 second' where job_id = $1")
        .bind(id)
        .execute(&f.pool)
        .await
        .unwrap();
    assert_eq!(queue::rescue(&f.pool).await.unwrap().retryable, vec![id]);
    REVOKED.notify_one();
    let report = worker.await.unwrap().unwrap();
    assert!(
        FENCED.load(Ordering::SeqCst),
        "ensure_lease() passed after the lease was lost"
    );
    assert_eq!(*WRITES.lock().unwrap(), ["before"]);
    assert_eq!(report.lost, 1, "{report:?}");
    assert_eq!(state_of(&f, id).await.state, "retryable");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Postgres: `bun run infra:up`, then `bun run test:integration`"]
async fn a_heartbeat_cannot_renew_a_lease_that_has_already_expired() {
    use news_core::job::{Handler, JobFuture, JobInput};
    use tokio::sync::Notify;
    static STARTED: Notify = Notify::const_new();
    static CHECK: Notify = Notify::const_new();
    static FENCED: AtomicBool = AtomicBool::new(false);
    fn stuck(input: JobInput) -> JobFuture {
        Box::pin(async move {
            input.lease.ensure_lease().await?;
            STARTED.notify_one();
            CHECK.notified().await;
            if input.lease.ensure_lease().await.is_err() {
                FENCED.store(true, Ordering::SeqCst);
            }
            // Only the worker's cancellation ends this handler.
            std::future::pending::<()>().await;
            Ok(json!({}))
        })
    }
    fn resolve(_: &str) -> Option<Handler> {
        Some(stuck)
    }
    let f = Fixture::migrated().await;
    let id = enqueue(&f, "test.stuck", "cpu").await;
    let mut opts = news_dispatch::worker::WorkOptions::new(vec!["cpu".into()], "t");
    opts.once = true;
    let worker = tokio::spawn(news_dispatch::worker::run(
        f.pool.clone(),
        opts,
        resolve,
        std::future::pending(),
    ));
    STARTED.notified().await;
    let held = state_of(&f, id).await;
    let lease_id = held.lease_id.unwrap();
    // The lease expires; the rescuer has not run yet.
    sqlx::query("update jobs set lease_until = now() - interval '1 second' where job_id = $1")
        .bind(id)
        .execute(&f.pool)
        .await
        .unwrap();
    // 1. The negative check.
    assert!(!queue::holds_lease(&f.pool, id, lease_id).await.unwrap());
    // 2. A heartbeat from the same holder must not bring the expired lease back.
    let err = queue::heartbeat(&f.pool, id, held.lease("t"), LEASE)
        .await
        .unwrap_err();
    assert_eq!(err.code, news_core::ErrorCode::Conflict, "{err}");
    assert!(!queue::holds_lease(&f.pool, id, lease_id).await.unwrap());
    // 3. The handler's own check fails and the worker cancels it.
    CHECK.notify_one();
    let report = worker.await.unwrap().unwrap();
    assert!(FENCED.load(Ordering::SeqCst));
    assert_eq!(report.lost, 1, "{report:?}");
    // The job is still expired, so the rescuer takes it back.
    assert_eq!(queue::rescue(&f.pool).await.unwrap().retryable, vec![id]);
}
