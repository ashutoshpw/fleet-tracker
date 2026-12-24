//! Load for a running server: many OsmAnd devices, each with its own connection.
//!
//! ```sh
//! DATABASE_URL=postgres://... cargo run --release -p fleet-server --example load -- \
//!     --devices 1000 --rate 500 --seconds 60 --address 127.0.0.1:5055
//! ```
//!
//! Adds the devices, users, geofences and notifications to the database, so use one that you can throw away.
//! Every device drives in circles through geofences, with changes of ignition, speed and battery.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context as _, Result, ensure};
use futures_util::StreamExt as _;
use sha2::{Digest as _, Sha256};
use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest as _;

struct Plan {
    devices: u32,
    /// Positions a second, all devices together.
    rate: f64,
    seconds: u64,
    address: String,
    /// Browsers that watch live, and the HTTP address that they use.
    browsers: u32,
    web: String,
}

fn plan() -> Result<Plan> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let mut given: HashMap<&str, &str> =
        arguments.chunks(2).filter_map(|pair| Some((pair.first()?.as_str(), pair.get(1)?.as_str()))).collect();
    let plan = Plan {
        devices: given.remove("--devices").unwrap_or("1000").parse()?,
        rate: given.remove("--rate").unwrap_or("500").parse()?,
        seconds: given.remove("--seconds").unwrap_or("60").parse()?,
        address: given.remove("--address").unwrap_or("127.0.0.1:5055").to_owned(),
        browsers: given.remove("--browsers").unwrap_or("0").parse()?,
        web: given.remove("--web").unwrap_or("127.0.0.1:8082").to_owned(),
    };
    ensure!(given.is_empty(), "unknown options: {:?}", given.keys());
    Ok(plan)
}

/// Every device belongs to a user and a group with geofences and notifications.
async fn prepare(pool: &PgPool, devices: u32) -> Result<()> {
    let statement = format!(
        "SET fleet.tenant_id = '1';
        INSERT INTO tc_users (id, name, email) SELECT n, 'User ' || n, 'load' || n || '@fleet.test'
            FROM generate_series(1, 20) AS n ON CONFLICT DO NOTHING;
        INSERT INTO tc_groups (id, name, attributes) SELECT n, 'Group ' || n, '{{\"speedLimit\": 45}}'
            FROM generate_series(1, 20) AS n ON CONFLICT DO NOTHING;
        INSERT INTO tc_devices (id, name, uniqueid, groupid) SELECT n, 'Load ' || n, 'load-' || n, 1 + n % 20
            FROM generate_series(1, {devices}) AS n ON CONFLICT DO NOTHING;
        INSERT INTO tc_geofences (id, name, area) SELECT n, 'Area ' || n,
            'CIRCLE (' || 28 + n * 0.01 || ' 77, 1000)' FROM generate_series(1, 100) AS n ON CONFLICT DO NOTHING;
        INSERT INTO tc_notifications (id, type, always, notificators) SELECT n, type, true, 'web' FROM unnest(ARRAY[
            'geofenceEnter', 'geofenceExit', 'deviceMoving', 'deviceStopped', 'ignitionOn', 'ignitionOff',
            'deviceOverspeed']) WITH ORDINALITY AS t (type, n) ON CONFLICT DO NOTHING;
        INSERT INTO tc_user_group (userid, groupid) SELECT n, n FROM generate_series(1, 20) AS n
            WHERE NOT EXISTS (SELECT FROM tc_user_group);
        INSERT INTO tc_group_geofence (groupid, geofenceid) SELECT 1 + n % 20, n FROM generate_series(1, 100) AS n
            WHERE NOT EXISTS (SELECT FROM tc_group_geofence);
        INSERT INTO tc_user_notification (userid, notificationid) SELECT u, n FROM generate_series(1, 20) AS u,
            generate_series(1, 7) AS n WHERE NOT EXISTS (SELECT FROM tc_user_notification)"
    );
    sqlx::raw_sql(&statement).execute(pool).await?;
    Ok(())
}

/// Where a device is after a number of steps.
fn position(device: u32, step: u64) -> String {
    let angle = (step as f64 * 0.05 + f64::from(device)).rem_euclid(std::f64::consts::TAU);
    let latitude = 28.0 + f64::from(1 + device % 100) * 0.01 + angle.sin() * 0.02;
    let longitude = 77.0 + angle.cos() * 0.02;
    let speed = if step % 40 < 6 { 0 } else { 15 + step % 35 };
    let ignition = step % 40 != 3;
    format!(
        "lat={latitude:.6}&lon={longitude:.6}&speed={speed}&bearing={:.0}&altitude=215&accuracy=6&batt={}&ignition={ignition}",
        angle.to_degrees(),
        100 - step % 100
    )
}

/// Signs in as one of the users and counts the positions and events that arrive.
async fn watch(pool: PgPool, plan: Arc<Plan>, number: u32, received: Arc<AtomicU64>) -> Result<()> {
    let session = format!("load-{number}");
    sqlx::query(
        "INSERT INTO fleet_sessions (idhash, userid, tenantid, expiresat) VALUES ($1, $2, 1, now() + '1 day')
         ON CONFLICT DO NOTHING",
    )
    .bind(hex::encode(Sha256::digest(&session)))
    .bind(i64::from(1 + number % 20))
    .execute(&pool)
    .await?;
    let mut request = format!("ws://{}/api/socket", plan.web).into_client_request()?;
    request.headers_mut().insert("cookie", format!("JSESSIONID={session}").parse()?);
    let (mut socket, _) = tokio_tungstenite::connect_async(request).await?;
    while let Some(message) = socket.next().await {
        if let Ok(text) = message?.into_text()
            && (text.starts_with("{\"positions\"") || text.starts_with("{\"events\""))
        {
            received.fetch_add(1, Ordering::Relaxed);
        }
    }
    Ok(())
}

struct Results {
    sent: AtomicU64,
    failed: AtomicU64,
    /// Answers by how many tenths of a millisecond they took.
    times: Vec<AtomicU64>,
}

async fn send(stream: &mut TcpStream, request: &str) -> Result<()> {
    stream.write_all(request.as_bytes()).await?;
    let mut buffer = [0; 512];
    let length = stream.read(&mut buffer).await?;
    ensure!(buffer[..length].starts_with(b"HTTP/1.1 200"), "{}", String::from_utf8_lossy(&buffer[..length]));
    Ok(())
}

async fn drive(plan: Arc<Plan>, device: u32, results: Arc<Results>, start: Instant) -> Result<()> {
    let interval = Duration::from_secs_f64(f64::from(plan.devices) / plan.rate);
    let end = start + Duration::from_secs(plan.seconds);
    // Spread over the interval, as real devices are.
    let mut next = start + interval.mul_f64(f64::from(device) / f64::from(plan.devices));
    let mut stream = TcpStream::connect(&plan.address).await?;
    stream.set_nodelay(true)?;
    let mut step = 0;
    while next < end {
        tokio::time::sleep_until(next.into()).await;
        let time = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH)?.as_millis();
        let query = position(device, step);
        let request = format!("GET /?id=load-{device}&timestamp={time}&{query} HTTP/1.1\r\nHost: load\r\n\r\n");
        // Counted from when it was due, so that a slow server can't slow its own measurement down.
        match send(&mut stream, &request).await {
            Ok(()) => {
                let index = (next.elapsed().as_micros() / 100) as usize;
                results.times[index.min(results.times.len() - 1)].fetch_add(1, Ordering::Relaxed);
                results.sent.fetch_add(1, Ordering::Relaxed);
            }
            Err(error) => {
                if results.failed.fetch_add(1, Ordering::Relaxed) == 0 {
                    eprintln!("the first failure: {error:#}");
                }
                stream = TcpStream::connect(&plan.address).await?;
            }
        }
        step += 1;
        next += interval;
    }
    Ok(())
}

impl Results {
    fn percentile(&self, share: f64) -> f64 {
        let total = self.sent.load(Ordering::Relaxed) as f64;
        let mut seen = 0;
        for (index, count) in self.times.iter().enumerate() {
            seen += count.load(Ordering::Relaxed);
            if seen as f64 >= total * share {
                return index as f64 / 10.0;
            }
        }
        f64::NAN
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let plan = Arc::new(plan()?);
    let options: PgConnectOptions = std::env::var("DATABASE_URL").context("DATABASE_URL is not set")?.parse()?;
    let options = options.options([("fleet.system", "on")]);
    let pool = PgPoolOptions::new().max_connections(1).connect_with(options).await?;
    prepare(&pool, plan.devices).await?;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let count =
        async || -> Result<i64> { Ok(sqlx::query_scalar("SELECT count(*) FROM tc_positions").fetch_one(&pool).await?) };
    let before = count().await?;

    let received = Arc::new(AtomicU64::default());
    for number in 0..plan.browsers {
        let work = watch(pool.clone(), plan.clone(), number, received.clone());
        tokio::spawn(async move {
            if let Err(error) = work.await {
                eprintln!("browser {number}: {error:#}");
            }
        });
    }
    let results = Arc::new(Results {
        sent: AtomicU64::default(),
        failed: AtomicU64::default(),
        times: (0..50_000).map(|_| AtomicU64::default()).collect(),
    });
    let start = Instant::now() + Duration::from_millis(200);
    let tasks: Vec<_> =
        (1..=plan.devices).map(|device| tokio::spawn(drive(plan.clone(), device, results.clone(), start))).collect();
    let mut lags = Vec::new();
    for _ in 0..plan.seconds / 5 {
        tokio::time::sleep(Duration::from_secs(5)).await;
        // How long ago the newest stored position was made shows whether the server keeps up.
        let query = "SELECT extract(epoch FROM now() - max(fixtime))::float8 FROM tc_positions WHERE fixtime > now() - interval '1 hour'";
        let lag: Option<f64> = sqlx::query_scalar(query).fetch_one(&pool).await?;
        lags.push(lag.unwrap_or(f64::INFINITY));
    }
    for task in tasks {
        task.await??;
    }
    let sent = results.sent.load(Ordering::Relaxed) as i64;
    let done = Instant::now();
    let mut stored = count().await? - before;
    while stored < sent && done.elapsed() < Duration::from_secs(60) {
        tokio::time::sleep(Duration::from_millis(100)).await;
        stored = count().await? - before;
    }
    println!(
        "sent {sent} in {} s, {:.0} a second, {} failed",
        plan.seconds,
        sent as f64 / plan.seconds as f64,
        results.failed.load(Ordering::Relaxed)
    );
    println!("stored {stored}, the last ones {:.1} s after the last answer", done.elapsed().as_secs_f64());
    let percentiles = [0.5, 0.9, 0.99, 0.999, 1.0].map(|share| results.percentile(share));
    println!(
        "answers within ms: 50% {}, 90% {}, 99% {}, 99.9% {}, all {}",
        percentiles[0], percentiles[1], percentiles[2], percentiles[3], percentiles[4]
    );
    println!("age of the newest stored position every 5 s: {lags:.1?}");
    if plan.browsers > 0 {
        println!("{} browsers got {} positions and events", plan.browsers, received.load(Ordering::Relaxed));
    }
    ensure!(stored == sent, "{} positions are missing", sent - stored);
    Ok(())
}
