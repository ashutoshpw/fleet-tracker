use serde_json::json;
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::TcpStream;

use crate::database_test;
use crate::support::{Fleet, free_port, protocols};

const DATA: &str = "INSERT INTO tc_users (id, name, email) VALUES (1, 'Ann', 'ann@fleet.test');
    INSERT INTO tc_devices (id, name, uniqueid) VALUES (1, 'Van', 'van-1');
    INSERT INTO tc_user_device (userid, deviceid) VALUES (1, 1);";

database_test! {
    async fn a_command_waits_until_the_device_asks(database) {
        database.run(DATA).await;
        let fleet = Fleet::start(database, &[]).await;
        let command = json!({"deviceId": 1, "type": "custom", "attributes": {"data": "hello"}});
        let (status, answer) = fleet.internal_json("POST", "/internal/commands/send", Some(command)).await;
        assert_eq!((status, &answer["queued"]), (200, &json!(true)), "{answer}");
        assert_eq!(answer["command"]["attributes"]["data"], "hello");
        assert_eq!(database.count("SELECT count(*) FROM tc_commands_queue").await, 1);

        let url = format!("http://127.0.0.1:{}/?id=van-1&lat=1&lon=1", fleet.device_port);
        assert_eq!(fleet.client.get(&url).send().await.unwrap().text().await.unwrap(), "hello");
        assert_eq!(fleet.client.get(&url).send().await.unwrap().text().await.unwrap(), "");
        assert_eq!(database.count("SELECT count(*) FROM tc_commands_queue").await, 0);
        database.wait_for("SELECT count(*) FROM tc_events WHERE type = 'queuedCommandSent'", 1).await;
        fleet.app.stop().await;
    }

    async fn a_connected_device_gets_commands_at_once(database) {
        database.run(DATA).await;
        // Queued by the API while the device is away.
        database.run("INSERT INTO tc_commands_queue (deviceid, type, textchannel, attributes)
            VALUES (1, 'custom', false, '{\"data\": \"first\"}')").await;
        let port = free_port();
        let fleet = Fleet::start_with(database, protocols(), &[("DEMO_PORT", &port.to_string())]).await;
        let mut device = BufReader::new(TcpStream::connect(("127.0.0.1", port)).await.unwrap());
        device.write_all(b"van-1,1,1\n").await.unwrap();
        let mut lines = device.lines();
        let mut received = [lines.next_line().await.unwrap().unwrap(), lines.next_line().await.unwrap().unwrap()];
        received.sort();
        assert_eq!(received, ["first", "ok"]);

        // Known from the protocol of the latest position.
        database.wait_for("SELECT count(*) FROM tc_devices WHERE positionid IS NOT NULL", 1).await;
        let types = fleet.internal_json("GET", "/internal/commands/types?deviceId=1&textChannel=false", None).await.1;
        assert_eq!(types, json!([{"type": "custom"}, {"type": "engineStop"}]));
        let command = json!({"deviceId": 1, "type": "engineStop", "attributes": {}});
        let (status, answer) = fleet.internal_json("POST", "/internal/commands/send", Some(command)).await;
        assert_eq!((status, answer), (200, json!({"queued": false})));
        assert_eq!(lines.next_line().await.unwrap().unwrap(), "stop");

        let unknown = json!({"deviceId": 1, "type": "engineResume", "attributes": {}});
        let (status, answer) = fleet.internal_json("POST", "/internal/commands/send", Some(unknown)).await;
        assert_eq!(status, 400);
        assert!(answer["error"].as_str().unwrap().contains("engineResume"), "{answer}");
        // A row that someone else adds is noticed too.
        database.run("INSERT INTO tc_commands_queue (deviceid, type, textchannel, attributes)
            VALUES (1, 'custom', false, '{\"data\": \"later\"}')").await;
        assert_eq!(lines.next_line().await.unwrap().unwrap(), "later");
        fleet.app.stop().await;
    }

    async fn an_event_can_send_a_saved_command(database) {
        database.run(DATA).await;
        database.run("INSERT INTO tc_commands (id, description, type, textchannel, attributes)
            VALUES (5, 'Stop', 'engineStop', false, '{}');
            INSERT INTO tc_notifications (id, type, always, notificators, commandid) VALUES (1, 'deviceOnline', true, 'command', 5);
            INSERT INTO tc_user_notification (userid, notificationid) VALUES (1, 1);").await;
        let port = free_port();
        let variables = [("DEMO_PORT", &*port.to_string()), ("EVENT_STATUS_ENABLE", "true")];
        let fleet = Fleet::start_with(database, protocols(), &variables).await;
        let mut device = BufReader::new(TcpStream::connect(("127.0.0.1", port)).await.unwrap()).lines();
        device.get_mut().write_all(b"van-1,1,1\n").await.unwrap();
        let mut received = [device.next_line().await.unwrap().unwrap(), device.next_line().await.unwrap().unwrap()];
        received.sort();
        assert_eq!(received, ["ok", "stop"]);
        fleet.app.stop().await;
    }

    async fn lists_what_protocols_can_do(database) {
        let fleet = Fleet::start_with(database, protocols(), &[]).await;
        let (_, protocols) = fleet.internal_json("GET", "/internal/protocols", None).await;
        let demo = protocols.as_array().unwrap().iter().find(|protocol| protocol["name"] == "demo").unwrap();
        assert_eq!(demo["dataCommands"], json!(["custom", "engineStop"]));
        let (_, types) = fleet.internal_json("GET", "/internal/commands/types", None).await;
        assert!(types.as_array().unwrap().len() > 30);
        fleet.app.stop().await;
    }
}
