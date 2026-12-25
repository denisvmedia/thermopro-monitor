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
        co2: None,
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
    show(
        ingest,
        SENSOR,
        Gap {
            from: now - 1800,
            to: now - 120,
        },
        now,
    );
    assigned(ingest, now).await
}

fn show(ingest: &Ingestion, sensor: &str, gap: Gap, now: i64) {
    ingest.update_view(
        Uuid::from_u128(1),
        now as u64,
        Some((sensor, vec![gap])),
        now,
    );
}

async fn assigned(ingest: &Ingestion, now: i64) -> Assignment {
    ingest
        .poll(OWNER, poll(SENSOR, now), now)
        .await
        .unwrap()
        .assignment
        .unwrap()
}

#[tokio::test]
async fn one_read_fills_separate_visible_gaps_without_writing_between_them() {
    let ingest = setup().await;
    let newest = Gap {
        from: NOW - 180,
        to: NOW - 120,
    };
    let older = Gap {
        from: NOW - 360,
        to: NOW - 300,
    };
    ingest.update_view(
        Uuid::from_u128(1),
        1,
        Some((SENSOR, vec![newest, older])),
        NOW,
    );
    let assignment = assigned(&ingest, NOW).await;
    assert_eq!(assignment.minutes, older.minutes(NOW));
    let report = Report::Decoded {
        asked_at: NOW,
        slots: vec![Some((23.0, 60.0)); assignment.minutes as usize],
    };
    assert_eq!(
        ingest
            .ingest(OWNER, &history_batch(&assignment, report), NOW)
            .await
            .unwrap()
            .added_history_rows,
        2
    );
    let rows = ingest.store.samples(SENSOR, NOW - 600, 20).await.unwrap();
    assert_eq!(
        rows.iter().map(|row| row.ts).collect::<Vec<_>>(),
        [older.from, newest.from]
    );
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn mac_sync_reads_only_the_requested_gaps_still_on_screen() {
    let ingest = setup().await;
    ingest.enable_local_sync();
    ingest.live.note_history_supported(SENSOR, true);
    ingest.live.merge(reading(SENSOR, NOW as f64, 21.0));
    let view = Uuid::from_u128(1);
    let newer = Gap {
        from: NOW - 180,
        to: NOW - 120,
    };
    let older = Gap {
        from: NOW - 360,
        to: NOW - 300,
    };
    ingest.update_view(view, 1, Some((SENSOR, vec![newer, older])), NOW);

    assert!(
        ingest
            .history_recovery(SENSOR, 2, NOW)
            .await
            .unwrap()
            .can_sync
    );
    assert!(!ingest.retry_history(view, 0, SENSOR, NOW).await.unwrap());
    assert!(!ingest.retry_history(view, 1, "AB03", NOW).await.unwrap());
    assert!(ingest.retry_history(view, 1, SENSOR, NOW).await.unwrap());
    assert!(!ingest.retry_history(view, 1, SENSOR, NOW).await.unwrap());
    // A zoom while the request waits can drop a gap, or expose another one.
    let outside = Gap {
        from: NOW - 540,
        to: NOW - 420,
    };
    ingest.update_view(view, 2, Some((SENSOR, vec![older, outside])), NOW + 1);
    let gaps = ingest.take_local_retry(SENSOR, NOW + 1);
    assert_eq!(gaps, vec![older]);
    assert!(ingest.take_local_retry(SENSOR, NOW + 1).is_empty());
    let added = ingest
        .local_visible_history(SENSOR, NOW as f64, NOW, &[Some((23.0, 60.0)); 10], &gaps)
        .await
        .unwrap();
    assert_eq!(added, 1);
    let rows = ingest.store.samples(SENSOR, NOW - 600, 20).await.unwrap();
    assert_eq!(
        rows.iter().map(|row| row.ts).collect::<Vec<_>>(),
        [older.from]
    );
    ingest
        .finish_local_retry(SENSOR, Some(added), &gaps, NOW + 2)
        .await
        .unwrap();
    assert_eq!(
        ingest
            .history_recovery(SENSOR, 1, NOW + 2)
            .await
            .unwrap()
            .last_result,
        Some("complete")
    );

    let later = NOW + MANUAL_RETRY_SECONDS;
    ingest.update_view(view, 3, Some((SENSOR, vec![outside])), later);
    assert!(ingest.retry_history(view, 3, SENSOR, later).await.unwrap());
    ingest.update_view(view, 4, None, later);
    assert!(ingest.take_local_retry(SENSOR, later).is_empty());
}

#[tokio::test]
async fn visible_recovery_commits_only_missing_slots_in_range_even_after_a_retry() {
    let ingest = setup().await;
    let live_slot = reading(SENSOR, (NOW - 60) as f64, 19.0);
    ingest
        .ingest(
            OWNER,
            &live_batch(vec![live_slot, reading(SENSOR, (NOW - 240) as f64, 20.0)]),
            NOW,
        )
        .await
        .unwrap();
    assert!(
        ingest
            .poll(OWNER, poll(SENSOR, NOW), NOW)
            .await
            .unwrap()
            .assignment
            .is_none()
    );
    show(
        &ingest,
        SENSOR,
        Gap {
            from: NOW - 360,
            to: NOW - 120,
        },
        NOW,
    );
    let first = assigned(&ingest, NOW).await;
    assert_eq!(first.minutes, 8);
    let mut slots = vec![Some((23.0, 60.0)); first.minutes as usize];
    slots[5] = None;
    slots[3] = Some((16.0, 60.0));
    let payload = history_batch(
        &first,
        Report::Decoded {
            asked_at: NOW,
            slots,
        },
    );
    let receipt = ingest.ingest(OWNER, &payload, NOW + 3600).await.unwrap();
    assert_eq!(receipt.added_history_rows, 2);
    assert_eq!(
        ingest
            .ingest(OWNER, &payload, NOW + 3601)
            .await
            .unwrap()
            .added_history_rows,
        2
    );
    assert_eq!(ingest.store.memory_read(SENSOR).await.unwrap(), None);
    let rows = ingest.store.samples(SENSOR, NOW - 600, 20).await.unwrap();
    assert_eq!(
        rows.iter()
            .map(|s| (s.ts, s.temperature))
            .collect::<Vec<_>>(),
        [
            (NOW - 360, 23.0),
            (NOW - 240, 20.0),
            (NOW - 180, 16.0),
            (NOW - 60, 19.0)
        ]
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
    let at = NOW + 3660;
    let old = Gap {
        from: at - (memory::MOST - 1) * 60,
        to: at - (memory::MOST - 60) * 60,
    };
    show(&ingest, SENSOR, old, at);
    let last = assigned(&ingest, at).await;
    assert_eq!(last.minutes, memory::MOST);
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
    assert_eq!(saved, 59);
    assert_eq!(
        ingest
            .ingest(OWNER, &raw, at + 3601)
            .await
            .unwrap()
            .added_history_rows,
        saved
    );
    assert_eq!(ingest.store.memory_read(SENSOR).await.unwrap(), None);
    assert_eq!(ingest.live.readings()[0].seen, (NOW - 60) as f64);
    let latest = ingest.store.latest().await.unwrap();
    assert_eq!(latest[0].seen, (NOW - 60) as f64);
}

#[tokio::test]
async fn a_failed_bundle_retries_only_the_newest_gap() {
    let ingest = setup().await;
    let newest = Gap {
        from: NOW - 180,
        to: NOW - 120,
    };
    let older = Gap {
        from: NOW - 360,
        to: NOW - 300,
    };
    ingest.update_view(
        Uuid::from_u128(1),
        1,
        Some((SENSOR, vec![newest, older])),
        NOW,
    );
    let first = assigned(&ingest, NOW).await;
    ingest
        .ingest(OWNER, &history_batch(&first, Report::Failed), NOW)
        .await
        .unwrap();
    let retry_at = NOW + 30;
    let retry = assigned(&ingest, retry_at).await;
    assert_eq!(retry.job_id, first.job_id);
    assert_eq!(retry.minutes, newest.minutes(retry_at));
    assert!(retry.minutes < first.minutes);
}

#[tokio::test]
async fn deferring_for_live_readings_keeps_the_bundle_and_does_not_count_an_error() {
    let ingest = setup().await;
    let newest = Gap {
        from: NOW - 180,
        to: NOW - 120,
    };
    let older = Gap {
        from: NOW - 360,
        to: NOW - 300,
    };
    ingest.update_view(
        Uuid::from_u128(1),
        1,
        Some((SENSOR, vec![newest, older])),
        NOW,
    );
    let job = assigned(&ingest, NOW).await;
    assert!(job.accepts_deferred);
    let notice = history_batch(&job, Report::Deferred);
    for _ in 0..2 {
        assert_eq!(
            ingest
                .ingest(OWNER, &notice, NOW)
                .await
                .unwrap()
                .added_history_rows,
            0
        );
    }
    let state = ingest.recovery_state(SENSOR).await.unwrap();
    assert_eq!(state.failures, 0);
    assert_eq!(ingest.live.history_errors.load(Ordering::Relaxed), 0);
    assert_eq!(ingest.live.history_deferred.load(Ordering::Relaxed), 1);
    assert_eq!(
        ingest
            .history_recovery(SENSOR, 2, NOW)
            .await
            .unwrap()
            .last_result,
        Some("deferred")
    );
    let retry_at = NOW + memory::PARTIAL_COOLDOWN;
    let retry = assigned(&ingest, retry_at).await;
    assert_eq!(retry.job_id, job.job_id);
    assert_eq!(retry.minutes, older.minutes(retry_at));
    assert_ne!(retry.attempt_id, job.attempt_id);
}

#[tokio::test]
async fn manual_retry_applies_only_to_the_open_chart_and_preserves_a_running_read() {
    let ingest = setup().await;
    let first = job(&ingest, NOW).await;
    let view = Uuid::from_u128(1);
    let revision = NOW as u64;
    assert!(
        !ingest
            .retry_history(view, revision, SENSOR, NOW)
            .await
            .unwrap()
    );
    ingest
        .ingest(OWNER, &history_batch(&first, Report::Failed), NOW)
        .await
        .unwrap();
    let next = NOW + 1;

    assert!(
        !ingest
            .retry_history(view, revision - 1, SENSOR, next)
            .await
            .unwrap()
    );
    assert!(
        !ingest
            .retry_history(view, revision, "AB03", next)
            .await
            .unwrap()
    );
    assert!(matches!(
        ingest
            .history_recovery(SENSOR, 1, next)
            .await
            .unwrap()
            .phase,
        RecoveryPhase::Offline
    ));
    ingest
        .ingest(
            OWNER,
            &live_batch(vec![reading(SENSOR, next as f64, 21.0)]),
            next,
        )
        .await
        .unwrap();
    let delayed = ingest.history_recovery(SENSOR, 1, next).await.unwrap();
    assert!(matches!(delayed.phase, RecoveryPhase::Backoff));
    assert_eq!(delayed.last_result, Some("failed"));
    assert_eq!(delayed.retry_at, Some(NOW + 30));

    assert!(
        ingest
            .retry_history(view, revision, SENSOR, next)
            .await
            .unwrap()
    );
    assert!(
        !ingest
            .retry_history(view, revision, SENSOR, next)
            .await
            .unwrap()
    );
    let mut both = poll(SENSOR, next);
    both.devices.extend(poll("AB03", next).devices);
    ingest.update_view(
        Uuid::from_u128(2),
        revision,
        Some((
            "AB03",
            vec![Gap {
                from: NOW - 180,
                to: NOW - 120,
            }],
        )),
        next,
    );
    let retry = ingest
        .poll(OWNER, both, next)
        .await
        .unwrap()
        .assignment
        .unwrap();
    assert_eq!(retry.job_id, first.job_id);
    assert_eq!(retry.sensor, SENSOR);
}

#[tokio::test]
async fn lease_is_stable_across_concurrent_requests_and_restart_and_fences_old_result() {
    let ingest = setup().await;
    let (a, b) = tokio::join!(job(&ingest, NOW), job(&ingest, NOW));
    assert_eq!(a.job_id, b.job_id);
    assert_eq!(a.attempt_id, b.attempt_id);
    let reopened = Ingestion::new(ingest.store.clone(), ingest.live.clone(), 60);
    show(
        &reopened,
        SENSOR,
        Gap {
            from: NOW - 1800,
            to: NOW - 120,
        },
        NOW + 1,
    );
    assert_eq!(assigned(&reopened, NOW + 1).await.attempt_id, a.attempt_id);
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
    show(
        &ingest,
        SENSOR,
        Gap {
            from: NOW - 1800,
            to: NOW - 120,
        },
        NOW,
    );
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
async fn a_disappearing_view_releases_an_unstarted_assignment_for_another_sensor() {
    let ingest = setup().await;
    let first = job(&ingest, NOW).await;
    let other = "AB03";
    show(
        &ingest,
        other,
        Gap {
            from: NOW - 600,
            to: NOW - 120,
        },
        NOW + 1,
    );
    let second = ingest
        .poll(OWNER, poll(other, NOW + 1), NOW + 1)
        .await
        .unwrap()
        .assignment
        .unwrap();
    assert_eq!(second.sensor, other);
    assert_ne!(second.attempt_id, first.attempt_id);
    assert_eq!(ingest.live.history_status(SENSOR), None);
}

#[tokio::test]
async fn zooming_replaces_an_unstarted_assignment_with_the_smaller_visible_gap() {
    let ingest = setup().await;
    let first = job(&ingest, NOW).await;
    show(
        &ingest,
        SENSOR,
        Gap {
            from: NOW - 900,
            to: NOW - 120,
        },
        NOW + 1,
    );

    let second = assigned(&ingest, NOW + 1).await;
    assert_ne!(second.attempt_id, first.attempt_id);
    assert!(second.minutes < first.minutes);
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

fn stored(minutes_ago: i64, co2: u16) -> Reading {
    Reading {
        co2: Some(co2),
        battery: None,
        rssi: None,
        ..reading("9012", (NOW - minutes_ago * 60) as f64, 23.0)
    }
}

#[tokio::test]
async fn stored_records_fill_gaps_and_leave_the_live_reading_alone() {
    let ingest = setup().await;
    assert!(
        ingest
            .poll(OWNER, poll(SENSOR, NOW), NOW)
            .await
            .unwrap()
            .accepts_records
    );
    let live = Reading {
        co2: Some(700),
        ..reading("9012", NOW as f64, 21.0)
    };
    ingest
        .ingest(OWNER, &live_batch(vec![live]), NOW)
        .await
        .unwrap();
    let batch = |readings| {
        serde_json::to_vec(&Batch {
            id: Uuid::new_v4(),
            payload: Payload::Records { readings },
        })
        .unwrap()
    };
    // Older than what a live reading may be: the monitor was away for days.
    let week = 7 * 24 * 60;
    let raw = batch(vec![stored(week, 640), stored(30, 792), stored(0, 801)]);
    for _ in 0..2 {
        let ack = ingest.ingest(OWNER, &raw, NOW).await.unwrap();
        assert_eq!(ack.added_history_rows, 2);
    }
    let rows = ingest.store.samples("9012", 0, 20).await.unwrap();
    assert_eq!(
        rows.iter().map(|r| (NOW - r.ts, r.co2)).collect::<Vec<_>>(),
        [(week * 60, Some(640)), (1800, Some(792)), (0, Some(700))]
    );
    assert_eq!(ingest.live.readings()[0].co2, Some(700));

    for wrong in [
        vec![],
        vec![stored(-10, 640)],
        vec![stored(400 * 24 * 60, 640)],
    ] {
        assert!(matches!(
            ingest.ingest(OWNER, &batch(wrong), NOW).await,
            Err(Reject::Invalid(_))
        ));
    }
    ingest.forget("9012", NOW as f64).await.unwrap();
    let ack = ingest
        .ingest(OWNER, &batch(vec![stored(60, 640)]), NOW)
        .await
        .unwrap();
    assert_eq!(ack.added_history_rows, 0);
}

#[tokio::test]
async fn local_records_wait_for_a_store_that_is_down() {
    let temp = tempfile::tempdir().unwrap();
    let url = format!("sqlite://{}", temp.path().join("main.db").display());
    let ingest = Ingestion::new(
        Arc::new(Store::open(&url).await.unwrap()),
        Live::new(BTreeMap::new(), false),
        60,
    );
    let other = sqlx::SqlitePool::connect(&url).await.unwrap();
    let rename = async |from: &str, to: &str| {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "ALTER TABLE {from} RENAME TO {to}"
        )))
        .execute(&other)
        .await
        .unwrap();
    };
    assert!(ingest.takes_records());
    rename("samples", "away").await;
    assert!(ingest.save_records(vec![stored(60, 640)]).await.is_err());
    assert!(!ingest.takes_records());
    rename("away", "samples").await;
    // The next visit asks for none, and saves the ones from before.
    assert_eq!(ingest.save_records(vec![]).await.unwrap(), 1);
    assert!(ingest.takes_records());
    assert_eq!(ingest.save_records(vec![]).await.unwrap(), 0);
}
