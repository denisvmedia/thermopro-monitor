use std::collections::{BTreeMap, BTreeSet};

use super::*;

const NOW: i64 = 1_800_000_000;
const OWNER: &str = "radio";
const SENSOR: &str = "A1B2";

fn reading(sensor: &str, seen: f64, temperature: f64) -> Reading {
    Reading {
        sensor: sensor.into(),
        name: "Some room".into(),
        seen,
        temperature,
        humidity: 50.0,
        battery: Some(100),
        rssi: Some(-70),
    }
}

fn live_batch(readings: Vec<Reading>) -> Vec<u8> {
    serde_json::to_vec(&Batch {
        id: Uuid::new_v4(),
        payload: Payload::Live { readings },
    })
    .unwrap()
}

fn history_batch(job: &Assignment, report: Report) -> Vec<u8> {
    serde_json::to_vec(&Batch {
        id: job.attempt_id,
        payload: Payload::History {
            job_id: job.job_id,
            sensor: job.sensor.clone(),
            report,
        },
    })
    .unwrap()
}

fn poll(sensor: &str, now: i64) -> Poll {
    Poll {
        scanning: true,
        progress: None,
        devices: vec![Available {
            sensor: sensor.into(),
            model: Model::Tp358s,
            history: true,
            seen: now as f64,
        }],
    }
}

async fn setup() -> Arc<Ingestion> {
    Ingestion::new(
        Arc::new(Store::open("sqlite::memory:").await.unwrap()),
        Live::new(BTreeMap::new(), false),
        60,
    )
}

async fn job(ingest: &Ingestion, now: i64) -> Assignment {
    ingest
        .poll(OWNER, poll(SENSOR, now), now)
        .await
        .unwrap()
        .assignment
        .unwrap()
}

#[tokio::test]
async fn first_day_and_maximum_read_keep_live_and_original_time_across_retry() {
    let ingest = setup().await;
    let live_slot = reading(SENSOR, (NOW - 60) as f64, 19.0);
    ingest
        .ingest(OWNER, &live_batch(vec![live_slot]), NOW)
        .await
        .unwrap();
    let first = job(&ingest, NOW).await;
    assert_eq!(first.minutes, 1440);
    let mut slots = vec![Some((23.0, 60.0)); first.minutes as usize];
    slots[2] = None;
    slots[3] = Some((16.0, 60.0));
    let payload = history_batch(
        &first,
        Report::Decoded {
            asked_at: NOW,
            slots,
        },
    );
    let receipt = ingest.ingest(OWNER, &payload, NOW + 3600).await.unwrap();
    assert_eq!(receipt.added_history_rows, 1437);
    assert_eq!(
        ingest
            .ingest(OWNER, &payload, NOW + 3601)
            .await
            .unwrap()
            .added_history_rows,
        1437
    );
    assert_eq!(ingest.store.memory_read(SENSOR).await.unwrap(), None);
    let rows = ingest.store.samples(SENSOR, NOW - 180, 5).await.unwrap();
    assert_eq!(
        rows.iter()
            .map(|s| (s.ts, s.temperature))
            .collect::<Vec<_>>(),
        [(NOW - 180, 16.0), (NOW - 60, 19.0)]
    );
    assert_eq!(rows[0].battery, None);
    assert_eq!(ingest.live.readings()[0].seen, (NOW - 60) as f64);
    assert!(matches!(
        ingest
            .ingest(OWNER, &history_batch(&first, Report::Failed), NOW + 3602)
            .await,
        Err(Reject::Conflict(_))
    ));
    assert!(
        ingest
            .poll(OWNER, poll(SENSOR, NOW + 3619), NOW + 3619)
            .await
            .unwrap()
            .assignment
            .is_none()
    );
    let last = job(&ingest, NOW + 3620).await;
    assert_eq!(last.minutes, memory::MOST);
    let at = NOW + 3620;
    let raw = history_batch(
        &last,
        Report::Decoded {
            asked_at: at,
            slots: vec![Some((-50.0, 100.0)); memory::MOST as usize],
        },
    );
    assert!(raw.len() <= BODY_LIMIT);
    let saved = ingest
        .ingest(OWNER, &raw, at + 3600)
        .await
        .unwrap()
        .added_history_rows;
    assert!(saved > 27_000);
    assert_eq!(
        ingest
            .ingest(OWNER, &raw, at + 3601)
            .await
            .unwrap()
            .added_history_rows,
        saved
    );
    assert_eq!(ingest.store.memory_read(SENSOR).await.unwrap(), Some(at));
    assert_eq!(ingest.live.readings()[0].seen, (NOW - 60) as f64);
    let latest = ingest.store.latest().await.unwrap();
    assert_eq!(latest[0].seen, (NOW - 60) as f64);
}

#[tokio::test]
async fn lease_is_stable_across_concurrent_requests_and_restart_and_fences_old_result() {
    let ingest = setup().await;
    let (a, b) = tokio::join!(job(&ingest, NOW), job(&ingest, NOW));
    assert_eq!(a.job_id, b.job_id);
    assert_eq!(a.attempt_id, b.attempt_id);
    let reopened = Ingestion::new(ingest.store.clone(), ingest.live.clone(), 60);
    assert_eq!(job(&reopened, NOW + 1).await.attempt_id, a.attempt_id);
    let mut checking = poll(SENSOR, NOW + 2);
    checking.progress = Some(Progress {
        attempt_id: a.attempt_id,
        phase: Phase::Reading,
    });
    assert!(
        reopened
            .poll(OWNER, checking, NOW + 2)
            .await
            .unwrap()
            .assignment
            .is_none()
    );
    assert_eq!(
        reopened.states().await.unwrap()[SENSOR]
            .lease
            .as_ref()
            .unwrap()
            .phase,
        Some(Phase::Reading)
    );
    let expired = NOW + LEASE_SECONDS;
    assert!(
        reopened
            .poll(OWNER, poll(SENSOR, expired), expired)
            .await
            .unwrap()
            .assignment
            .is_none()
    );
    let retry = job(&reopened, expired + 30).await;
    assert_eq!(retry.job_id, a.job_id);
    assert_ne!(retry.attempt_id, a.attempt_id);
    let raw = history_batch(
        &a,
        Report::Decoded {
            asked_at: NOW,
            slots: vec![Some((24.0, 50.0)); 10],
        },
    );
    assert!(matches!(
        reopened.ingest(OWNER, &raw, expired + 30).await,
        Err(Reject::Conflict(_))
    ));
    assert_eq!(reopened.store.memory_read(SENSOR).await.unwrap(), None);
}

#[tokio::test]
async fn failures_short_and_empty_reads_have_distinct_state_without_false_checkpoint() {
    let ingest = setup().await;
    let first = job(&ingest, NOW).await;
    let invalid = history_batch(
        &first,
        Report::Decoded {
            asked_at: NOW,
            slots: vec![None; first.minutes as usize + 1],
        },
    );
    assert!(matches!(
        ingest.ingest(OWNER, &invalid, NOW).await,
        Err(Reject::Invalid(_))
    ));
    ingest
        .ingest(OWNER, &history_batch(&first, Report::Failed), NOW)
        .await
        .unwrap();
    let next = job(&ingest, NOW + 30).await;
    ingest
        .ingest(
            OWNER,
            &history_batch(
                &next,
                Report::Decoded {
                    asked_at: NOW + 30,
                    slots: Vec::new(),
                },
            ),
            NOW + 30,
        )
        .await
        .unwrap();
    assert!(matches!(
        ingest.states().await.unwrap()[SENSOR].outcome,
        Some(Outcome::Empty)
    ));
    let next = job(&ingest, NOW + 90).await;
    ingest
        .ingest(
            OWNER,
            &history_batch(
                &next,
                Report::Decoded {
                    asked_at: NOW + 90,
                    slots: vec![None; 30],
                },
            ),
            NOW + 90,
        )
        .await
        .unwrap();
    assert!(matches!(
        ingest.states().await.unwrap()[SENSOR].outcome,
        Some(Outcome::Short)
    ));
    assert_eq!(ingest.store.memory_read(SENSOR).await.unwrap(), None);
    assert_eq!(ingest.store.first_ts(SENSOR).await.unwrap(), None);
}

#[tokio::test]
async fn recording_policy_keeps_discovery_and_forget_fences_delayed_packets() {
    let store = Arc::new(Store::open("sqlite::memory:").await.unwrap());
    let live = Live::ignoring(
        BTreeMap::from([(SENSOR.into(), "Office".into())]),
        true,
        BTreeSet::from(["AA22".into()]),
    );
    let ingest = Ingestion::new(store.clone(), live.clone(), 60);
    let mut unknown = poll("A1B3", NOW);
    unknown.devices.push(Available {
        sensor: SENSOR.into(),
        model: Model::Unsupported,
        history: true,
        seen: NOW as f64,
    });
    assert!(
        ingest
            .poll(OWNER, unknown, NOW)
            .await
            .unwrap()
            .assignment
            .is_none()
    );
    assert_eq!(live.history_supported(SENSOR), Some(false));
    assert_eq!(live.history_supported("A1B3"), Some(true));
    let raw = live_batch(vec![
        reading(SENSOR, (NOW - 10) as f64, 19.0),
        reading("A1B3", (NOW - 10) as f64, 19.0),
        reading("AA22", (NOW - 10) as f64, 19.0),
    ]);
    ingest.ingest(OWNER, &raw, NOW).await.unwrap();
    assert_eq!(live.heard(NOW as f64).len(), 2);
    assert_eq!(live.readings()[0].name, "Office");
    assert_eq!(store.first_ts("A1B3").await.unwrap(), None);
    assert_eq!(store.first_ts("AA22").await.unwrap(), None);
    let old = job(&ingest, NOW).await;
    ingest.forget(SENSOR, NOW as f64 + 0.5).await.unwrap();
    assert!(matches!(
        ingest
            .ingest(OWNER, &history_batch(&old, Report::Failed), NOW + 1)
            .await,
        Err(Reject::Conflict(_))
    ));
    let delayed = live_batch(vec![reading(SENSOR, NOW as f64, 15.0)]);
    ingest.ingest(OWNER, &delayed, NOW + 1).await.unwrap();
    assert_eq!(store.first_ts(SENSOR).await.unwrap(), None);
    let fresh = live_batch(vec![reading(SENSOR, NOW as f64 + 1.0, 22.0)]);
    ingest.ingest(OWNER, &fresh, NOW + 2).await.unwrap();
    assert_eq!(
        store.samples(SENSOR, NOW, 1).await.unwrap()[0].temperature,
        22.0
    );
}

#[tokio::test]
async fn recent_live_does_not_hide_internal_gap_and_in_range_return_checks_again() {
    let ingest = setup().await;
    ingest
        .store
        .set_memory_read(SENSOR, NOW - 1800)
        .await
        .unwrap();
    ingest
        .ingest(
            OWNER,
            &live_batch(vec![reading(SENSOR, (NOW - 60) as f64, 19.0)]),
            NOW,
        )
        .await
        .unwrap();
    let mut offline = poll(SENSOR, NOW - 600);
    assert!(
        ingest
            .poll(OWNER, offline.clone(), NOW)
            .await
            .unwrap()
            .assignment
            .is_none()
    );
    offline.devices[0].seen = NOW as f64;
    let assignment = ingest
        .poll(OWNER, offline, NOW)
        .await
        .unwrap()
        .assignment
        .unwrap();
    assert_eq!(assignment.minutes, 32);
}

#[tokio::test]
async fn coalesces_multiple_live_observations_in_the_same_batch_and_bucket() {
    let ingest = setup().await;
    let data = live_batch(vec![
        reading(SENSOR, NOW as f64 + 20.0, 21.0),
        reading(SENSOR, NOW as f64 + 5.0, 19.0),
        reading(SENSOR, NOW as f64 + 12.0, 20.0),
        reading(SENSOR, NOW as f64 - 70.0, 18.0),
    ]);
    ingest.ingest(OWNER, &data, NOW + 21).await.unwrap();
    let rows = ingest.store.samples(SENSOR, NOW - 120, 5).await.unwrap();
    assert_eq!(
        rows.iter()
            .map(|r| (r.ts, r.temperature))
            .collect::<Vec<_>>(),
        [(NOW - 120, 18.0), (NOW, 21.0)]
    );
    assert_eq!(ingest.live.readings()[0].seen, NOW as f64 + 20.0);
    assert_eq!(
        ingest
            .ingest(OWNER, &data, NOW + 30)
            .await
            .unwrap()
            .added_history_rows,
        0
    );
}
