use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::json;
use sqlx::postgres::PgConnectOptions;
use tokio::net::{TcpListener, TcpStream};

use crate::database_test;
use crate::support::{Fleet, TestDatabase};

const DEVICES: i64 = 5;

/// Sends numbered positions for each device, one after the other, and repeats what was not answered.
async fn send(port: u16, device: i64, first: i64, last: i64, stopped: Arc<AtomicBool>) -> i64 {
    let client = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(5)).build().unwrap();
    for number in first..=last {
        let time = 1_766_570_000 + number;
        let query = format!("id=d{device}&timestamp={time}&lat=1&lon=1&number={number}");
        let sent = client.post(format!("http://127.0.0.1:{port}/?{query}")).send().await;
        if stopped.load(Ordering::Relaxed) || !sent.is_ok_and(|response| response.status() == 200) {
            return number;
        }
    }
    last + 1
}

/// Every number is there, in the order of the IDs. Only the one that was sent twice may be there twice.
async fn check(database: &TestDatabase, total: i64, repeated: &[i64]) {
    database.wait_for("SELECT count(DISTINCT (deviceid, fixtime)) FROM tc_positions", DEVICES * total).await;
    database.wait_for("SELECT count(*) FROM fleet_position_inbox", 0).await;
    for device in 1..=DEVICES {
        let query = format!(
            "SELECT (attributes ->> 'number')::float8::int8 AS n FROM tc_positions
            WHERE deviceid = {device} ORDER BY id"
        );
        let numbers: Vec<i64> = database.rows(&query).await.iter().map(|row| row["n"].as_i64().unwrap()).collect();
        let mut expected: Vec<i64> = (1..=total).collect();
        let sent_twice = repeated[device as usize - 1];
        if numbers.len() as i64 == total + 1 {
            expected.insert(sent_twice as usize, sent_twice);
        }
        assert_eq!(numbers, expected, "device {device}");
    }
    let latest = "SELECT d.id, extract(epoch FROM p.fixtime)::int8 AS time FROM tc_devices d
        JOIN tc_positions p ON p.id = d.positionid";
    for row in database.rows(latest).await {
        assert_eq!(row["time"], json!(1_766_570_000 + total), "{row}");
    }
}

async fn interrupt(database: &TestDatabase, crash: bool) {
    const TOTAL: i64 = 400;
    let devices: Vec<String> = (1..=DEVICES).map(|id| format!("({id}, 'd{id}', 'd{id}')")).collect();
    database.run(&format!("INSERT INTO tc_devices (id, name, uniqueid) VALUES {}", devices.join(","))).await;
    // With the reply held back until a position is safe, an answered one is never lost, not even in a crash.
    let variables = [("SERVER_DELAY_ACKNOWLEDGEMENT", "true"), ("SERVER_BUFFERING_THRESHOLD", "200")];
    let fleet = Fleet::start(database, &variables).await;
    let stopped = Arc::new(AtomicBool::new(false));
    let start = |port: u16, first: Vec<i64>| {
        let stopped = stopped.clone();
        let tasks: Vec<_> = (1..=DEVICES)
            .zip(first)
            .map(|(device, first)| tokio::spawn(send(port, device, first, TOTAL, stopped.clone())))
            .collect();
        async move {
            let mut reached = Vec::new();
            for task in tasks {
                reached.push(task.await.unwrap());
            }
            reached
        }
    };
    let sending = start(fleet.device_port, vec![1; DEVICES as usize]);
    database.wait_for("SELECT least(count(*), 100) FROM tc_positions", 100).await;
    if crash {
        fleet.app.kill().await;
    } else {
        fleet.app.stop().await;
    }
    let reached = sending.await;
    assert!(reached.iter().all(|number| *number <= TOTAL), "the restart came too late: {reached:?}");
    let left = database.count("SELECT count(*) FROM fleet_position_inbox").await;
    println!("restart at {reached:?} with {left} positions in the inbox");
    assert!(left > 0, "nothing was under way");

    let fleet = Fleet::start(database, &variables).await;
    let finished = start(fleet.device_port, reached.clone()).await;
    assert_eq!(finished, vec![TOTAL + 1; DEVICES as usize]);
    check(database, TOTAL, &reached).await;
    fleet.app.stop().await;
}

/// Passes connections on to Postgres, until told to cut them.
struct Cable {
    port: u16,
    connected: tokio::sync::watch::Sender<bool>,
}

impl Cable {
    async fn new(target: String) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let (connected, watcher) = tokio::sync::watch::channel(true);
        tokio::spawn(async move {
            while let Ok((mut client, _)) = listener.accept().await {
                let (target, mut watcher) = (target.clone(), watcher.clone());
                tokio::spawn(async move {
                    if !*watcher.borrow() {
                        return;
                    }
                    let mut server = TcpStream::connect(target).await.unwrap();
                    tokio::select! {
                        _ = tokio::io::copy_bidirectional(&mut client, &mut server) => {}
                        _ = watcher.wait_for(|connected| !connected) => {}
                    }
                });
            }
        });
        Self { port, connected }
    }
}

database_test! {
    async fn waits_while_the_database_is_away(database) {
        database.run("INSERT INTO tc_devices (id, name, uniqueid) VALUES (1, 'd1', 'd1')").await;
        let options: PgConnectOptions = database.url.parse().unwrap();
        let cable = Cable::new(format!("{}:{}", options.get_host(), options.get_port())).await;
        let url = database.url.replace(&format!(":{}/", options.get_port()), &format!(":{}/", cable.port));
        let fleet = Fleet::start(database, &[("DATABASE_URL", &url)]).await;
        fleet.osmand("id=d1&timestamp=1766570001&lat=1&lon=1").await;
        database.wait_for("SELECT count(*) FROM tc_positions", 1).await;

        cable.connected.send(false).unwrap();
        for number in 2..=50 {
            // Known devices don't need the database, so they are answered all the same.
            assert_eq!(fleet.osmand(&format!("id=d1&timestamp={}&lat=1&lon=1", 1_766_570_000 + number)).await, 200);
        }
        // Nobody announces this one while the connection is cut.
        database.run("INSERT INTO tc_devices (id, name, uniqueid) VALUES (2, 'd2', 'd2')").await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(database.count("SELECT count(*) FROM tc_positions").await, 1);

        cable.connected.send(true).unwrap();
        database.wait_for("SELECT count(*) FROM tc_positions", 50).await;
        let order = "SELECT count(*) FROM (SELECT fixtime < lag(fixtime) OVER (ORDER BY id) AS wrong FROM tc_positions) AS t WHERE wrong";
        assert_eq!(database.count(order).await, 0);
        for _ in 0..100 {
            if fleet.osmand("id=d2&lat=1&lon=1").await == 200 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        database.wait_for("SELECT count(*) FROM tc_positions WHERE deviceid = 2", 1).await;
        fleet.app.stop().await;
    }

    async fn a_restart_loses_and_reorders_nothing(database) {
        interrupt(database, false).await;
    }

    async fn a_crash_loses_and_reorders_nothing(database) {
        interrupt(database, true).await;
    }
}
