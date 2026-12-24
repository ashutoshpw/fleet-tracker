//! Other systems that the server talks to.

use serde_json::{Value as Json, json};
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};

use crate::support::{Fleet, web_stub};
use crate::{database_test, demo};

const DATA: &str = "INSERT INTO tc_users (id, name, email) VALUES (1, 'Ann', 'ann@fleet.test');
    INSERT INTO tc_devices (id, name, uniqueid, phone) VALUES (1, 'Van', 'van-1', '+49170');
    INSERT INTO tc_user_device (userid, deviceid) VALUES (1, 1);";

database_test! {
    async fn positions_and_events_are_forwarded(database) {
        database.run(DATA).await;
        let ((positions_url, mut positions), (events_url, mut events)) = (web_stub().await, web_stub().await);
        let variables = [
            ("FORWARD_URL", positions_url.as_str()),
            ("FORWARD_TYPE", "json"),
            ("EVENT_FORWARD_URL", events_url.as_str()),
            ("EVENT_FORWARD_HEADER", "Authorization: token"),
        ];
        let fleet = Fleet::start(database, &variables).await;
        fleet.osmand("id=van-1&lat=1&lon=2&alarm=sos").await;
        let position: Json = serde_json::from_str(&positions.recv().await.unwrap().body).unwrap();
        assert_eq!(position["position"]["longitude"], 2.0);
        assert_eq!(position["device"]["uniqueId"], "van-1");
        let event = events.recv().await.unwrap();
        assert_eq!(event.authorization.as_deref(), Some("token"));
        let event: Json = serde_json::from_str(&event.body).unwrap();
        assert_eq!((&event["event"]["type"], &event["position"]["latitude"]), (&json!("alarm"), &json!(1.0)));
        assert_eq!(event["event"]["positionId"], event["position"]["id"]);
        fleet.app.stop().await;
    }

    async fn text_commands_go_out_as_sms(database) {
        database.run(DATA).await;
        let (url, mut messages) = web_stub().await;
        let template = r#"{"to": "{phone}", "text": "{message}"}"#;
        let variables = [("SMS_HTTP_URL", url.as_str()), ("SMS_HTTP_TEMPLATE", template), ("SMS_HTTP_AUTHORIZATION", "key")];
        let fleet = Fleet::start(database, &variables).await;
        let command = json!({"deviceId": 1, "type": "custom", "textChannel": true, "attributes": {"data": "STATUS#"}});
        let (status, answer) = fleet.internal_json("POST", "/internal/commands/send", Some(command)).await;
        assert_eq!((status, answer), (200, json!({"queued": false})));
        let message = messages.recv().await.unwrap();
        assert_eq!(message.authorization.as_deref(), Some("key"));
        assert_eq!(serde_json::from_str::<Json>(&message.body).unwrap(), json!({"to": "+49170", "text": "STATUS#"}));
        let (_, report) = fleet.internal_json("GET", "/internal/statistics", None).await;
        assert_eq!(report["smsSent"], 1);
        fleet.app.stop().await;
    }

    async fn addresses_are_looked_up(database) {
        database.run(DATA).await;
        let (url, mut requests) = web_stub().await;
        let variables =
            [("GEOCODER_TYPE", "nominatim"), ("GEOCODER_URL", &url), ("GEOCODER_IGNORE_POSITIONS", "false")];
        let fleet = Fleet::start(database, &variables).await;
        // The stub has no address to offer, which must not hold the position up.
        fleet.osmand("id=van-1&lat=1.5&lon=2.5").await;
        assert!(requests.recv().await.unwrap().path.contains("1.5"));
        database.wait_for("SELECT count(*) FROM tc_positions WHERE address IS NULL", 1).await;
        fleet.app.stop().await;
    }

    async fn polls_servers_and_connects_again(database) {
        database.run(DATA).await;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port().to_string();
        let variables = [("DEMOPOLL_PORT", port.as_str()), ("DEMOPOLL_ADDRESS", "127.0.0.1"), ("DEMOPOLL_INTERVAL", "1")];
        let fleet = Fleet::start_with(database, vec![demo::polling_protocol()], &variables).await;
        for latitude in [1, 2] {
            let (stream, _) = listener.accept().await.unwrap();
            let mut stream = BufReader::new(stream);
            let mut line = String::new();
            stream.read_line(&mut line).await.unwrap();
            assert_eq!(line, "more\n");
            stream.write_all(format!("van-1,{latitude},1\n").as_bytes()).await.unwrap();
            line.clear();
            stream.read_line(&mut line).await.unwrap();
            assert_eq!(line, "ok\n");
        }
        database.wait_for("SELECT count(*) FROM tc_positions", 2).await;
        fleet.app.stop().await;
    }
}
