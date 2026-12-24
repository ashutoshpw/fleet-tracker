use std::time::Duration;

use axum::Router;
use axum::extract::Request;
use axum::response::IntoResponse;
use futures_util::SinkExt as _;
use serde_json::json;
use tokio_tungstenite::tungstenite::Message;

use crate::database_test;
use crate::support::{Browser, Fleet};

const DATA: &str = "INSERT INTO tc_users (id, name, email) VALUES (1, 'Ann', 'ann@fleet.test'),
    (2, 'Bob', 'bob@fleet.test');
    INSERT INTO tc_devices (id, name, uniqueid) VALUES (1, 'Van', 'van-1');
    INSERT INTO tc_user_device (userid, deviceid) VALUES (1, 1);";

async fn is_closed(browser: &mut Browser) -> bool {
    while let Some(message) = browser.next(Duration::from_secs(10)).await {
        if matches!(message, Message::Close(_)) {
            return true;
        }
    }
    false
}

database_test! {
    async fn a_socket_needs_a_login(database) {
        database.run(DATA).await;
        let fleet = Fleet::start(database, &[("WEB_SERVICE_ACCOUNT_TOKEN", "service")]).await;
        assert_eq!(fleet.client.get(fleet.url("/api/socket")).send().await.unwrap().status(), 405);
        for path in ["/api/socket", "/api/socket?token=bad"] {
            let url = format!("ws://{}{path}", fleet.app.web_address);
            let error = tokio_tungstenite::connect_async(url).await.unwrap_err();
            assert!(error.to_string().contains("401"), "{error}");
        }
        let url = format!("ws://{}/api/socket?token=service", fleet.app.web_address);
        tokio_tungstenite::connect_async(url).await.unwrap();
        fleet.app.stop().await;
    }

    async fn a_socket_closes_when_the_user_may_no_longer_look(database) {
        database.run(DATA).await;
        let fleet = Fleet::start(database, &[]).await;
        let mut disabled = fleet.browser(&database.sign_in(1, 1).await).await;
        disabled.wait_for("positions").await;
        database.run("UPDATE tc_users SET disabled = true WHERE id = 1").await;
        assert!(is_closed(&mut disabled).await);

        let mut removed = fleet.browser(&database.sign_in(1, 2).await).await;
        removed.wait_for("positions").await;
        fleet.internal("POST", "/internal/users/2/disconnect").send().await.unwrap();
        assert!(is_closed(&mut removed).await);

        let mut open = fleet.browser(&database.sign_in(1, 2).await).await;
        open.wait_for("positions").await;
        fleet.app.stop().await;
        assert!(is_closed(&mut open).await);
    }

    async fn permissions_apply_at_once(database) {
        database.run(DATA).await;
        let fleet = Fleet::start(database, &[]).await;
        let mut browser = fleet.browser(&database.sign_in(1, 2).await).await;
        browser.wait_for("positions").await;
        database.run("INSERT INTO tc_user_device (userid, deviceid) VALUES (2, 1)").await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        fleet.osmand("id=van-1&lat=1&lon=1").await;
        assert_eq!(browser.wait_for("positions").await[0]["deviceId"], 1);
        fleet.app.stop().await;
    }

    async fn shows_logs_and_events_from_the_api(database) {
        database.run(DATA).await;
        let fleet = Fleet::start(database, &[]).await;
        let mut browser = fleet.browser(&database.sign_in(1, 1).await).await;
        browser.0.send(Message::text(r#"{"logs": true}"#)).await.unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        fleet.osmand("id=van-1&lat=1&lon=1").await;
        let logs = browser.wait_for("logs").await;
        assert_eq!((&logs[0]["protocol"], &logs[0]["uniqueId"]), (&json!("osmand"), &json!("van-1")), "{logs}");

        let event = json!({"id": 9, "type": "queuedCommandSent", "deviceId": 1, "attributes": {"a": 1}});
        let pushed = json!({"userIds": [1], "event": event});
        fleet.internal("POST", "/internal/socket/events").json(&pushed).send().await.unwrap();
        let events = browser.wait_for("events").await;
        assert_eq!((&events[0]["id"], &events[0]["attributes"]["a"]), (&json!(9), &json!(1)));
        fleet.app.stop().await;
    }

    async fn media_is_for_those_who_see_the_device(database) {
        database.run(DATA).await;
        let fleet = Fleet::start(database, &[]).await;
        let put = fleet.internal("PUT", "/internal/media/van-1/a.jpg").body("picture").send().await.unwrap();
        assert_eq!(put.status(), 204);
        let get = async |path: &str, cookie: &str| {
            let request = fleet.client.get(fleet.url(path)).header("cookie", cookie);
            let response = request.send().await.unwrap();
            assert_eq!(response.headers()["content-security-policy"], "sandbox");
            (response.status().as_u16(), response.text().await.unwrap())
        };
        let (owner, other) = (database.sign_in(1, 1).await, database.sign_in(1, 2).await);
        assert_eq!(get("/api/media/van-1/a.jpg", &owner).await, (200, "picture".to_owned()));
        assert_eq!(get("/api/media/van-1/b.jpg", &owner).await.0, 404);
        assert_eq!(get("/api/media/van-1/..%2Fa.jpg", &owner).await.0, 404);
        assert_eq!(get("/api/media/van-1/a.jpg", &other).await.0, 403);
        assert_eq!(get("/api/media/van-1/a.jpg", "").await.0, 401);
        let stream = fleet.client.get(fleet.url("/api/stream/1/0/live.m3u8")).header("cookie", &owner);
        assert!(stream.send().await.unwrap().text().await.unwrap().starts_with("#EXTM3U"));

        // The next owner of an identifier doesn't get the files with it.
        let unknown = fleet.internal("PUT", "/internal/media/nobody/a.jpg").body("picture").send().await.unwrap();
        assert_eq!(unknown.status(), 404);
        database.run("DELETE FROM tc_devices WHERE id = 1; INSERT INTO fleet_tenants (id, name) VALUES (7, 'Next')").await;
        let next = "INSERT INTO tc_users (id, name, email, administrator) VALUES (70, 'Next', 'next@x.test', true); \
                    INSERT INTO tc_devices (id, name, uniqueid) VALUES (70, 'Van', 'van-1')";
        database.run_as(7, next).await;
        let next = database.sign_in(7, 70).await;
        for _ in 0..50 {
            if get("/api/media/van-1/a.jpg", &next).await.0 != 403 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        assert_eq!(get("/api/media/van-1/a.jpg", &next).await.0, 404);
        assert_eq!(fleet.internal("GET", "/internal/media/van-1/a.jpg").send().await.unwrap().status(), 404);
        fleet.app.stop().await;
    }

    async fn internal_calls_need_the_secret(database) {
        let fleet = Fleet::start(database, &[]).await;
        let url = fleet.url("/internal/health");
        assert_eq!(fleet.client.get(&url).send().await.unwrap().status(), 401);
        assert_eq!(fleet.client.get(&url).bearer_auth("wrong").send().await.unwrap().status(), 401);
        assert_eq!(fleet.internal_json("GET", "/internal/health", None).await.1["status"], "ok");
        assert_eq!(fleet.client.get(fleet.url("/healthz")).send().await.unwrap().status(), 200);
        fleet.app.stop().await;
    }

    async fn everything_else_goes_to_the_web_app(database) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let web = Router::new().fallback(async |request: Request| {
            let headers = request.headers();
            let header = |name: &str| headers.get(name).map_or("-", |value| value.to_str().unwrap()).to_owned();
            let seen = [header("x-forwarded-host"), header("x-forwarded-proto"), header("cookie"), header("te")];
            let line = format!("{} {} {}", request.method(), request.uri(), seen.join(" "));
            let body = axum::body::to_bytes(request.into_body(), 1000).await.unwrap();
            let cookies = [("set-cookie", "a=1; Path=/"), ("location", "/login")];
            (axum::http::StatusCode::FOUND, cookies, format!("{line} {}", String::from_utf8_lossy(&body))).into_response()
        });
        tokio::spawn(async move { axum::serve(listener, web).await });

        let fleet = Fleet::start(database, &[("FLEET_WEB_ORIGIN", &origin)]).await;
        let client = reqwest::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none()).build().unwrap();
        let request = client.post(fleet.url("/api/session?a=%20b")).header("host", "fleet.test");
        let response = request.header("cookie", "JSESSIONID=1").body("email=x").send().await.unwrap();
        assert_eq!((response.status().as_u16(), &response.headers()["set-cookie"]), (302, &"a=1; Path=/".parse().unwrap()));
        assert_eq!(response.headers()["location"], "/login");
        let seen = response.text().await.unwrap();
        assert_eq!(seen, "POST /api/session?a=%20b fleet.test http JSESSIONID=1 - email=x");
        fleet.app.stop().await;
    }
}
