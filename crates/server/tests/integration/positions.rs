use std::time::Duration;

use serde_json::{Value as Json, json};

use crate::database_test;
use crate::support::{Fleet, web_stub};

const USERS: &str = "INSERT INTO tc_users (id, name, email) VALUES (1, 'Ann', 'ann@fleet.test');
    INSERT INTO tc_devices (id, name, uniqueid) VALUES (1, 'Van', 'van-1');
    INSERT INTO tc_user_device (userid, deviceid) VALUES (1, 1);";

database_test! {
    async fn a_position_reaches_the_database_and_browsers(database) {
        database.run(USERS).await;
        let fleet = Fleet::start(database, &[]).await;
        let mut browser = fleet.browser(&database.sign_in(1, 1).await).await;
        assert_eq!(browser.wait_for("positions").await, json!([]));

        let status = fleet
            .osmand("id=van-1&timestamp=1766570000&lat=28.5&lon=77.25&speed=10&bearing=90&batt=80&note=hi")
            .await;
        assert_eq!(status, 200);

        let devices = browser.wait_for("devices").await;
        assert_eq!((&devices[0]["id"], &devices[0]["status"]), (&json!(1), &json!("online")));
        let positions = browser.wait_for("positions").await;
        let position = &positions[0];
        assert_eq!(position["fixTime"], "2025-12-24T09:53:20.000+00:00");
        assert_eq!((&position["latitude"], &position["longitude"]), (&json!(28.5), &json!(77.25)));
        assert_eq!((&position["protocol"], &position["speed"]), (&json!("osmand"), &json!(10.0)));
        assert_eq!(position["attributes"]["batteryLevel"], 80.0);
        assert_eq!((&position["attributes"]["note"], &position["attributes"]["motion"]), (&json!("hi"), &json!(true)));

        let rows = database.rows("SELECT * FROM tc_positions").await;
        assert_eq!((rows.len(), &rows[0]["id"], &rows[0]["tenantid"]), (1, &position["id"], &json!(1)));
        assert_eq!((&rows[0]["course"], &rows[0]["valid"]), (&json!(90), &json!(true)));
        let device = &database.rows("SELECT * FROM tc_devices").await[0];
        assert_eq!((&device["positionid"], &device["motionstate"]), (&position["id"], &json!(false)));
        database.wait_for("SELECT count(*) FROM tc_devices WHERE status = 'online' AND lastupdate > now() - interval '1 minute'", 1).await;
        assert_eq!(database.count("SELECT count(*) FROM fleet_position_inbox").await, 0);
        fleet.app.stop().await;
    }

    async fn an_older_position_does_not_become_the_latest(database) {
        database.run(USERS).await;
        let fleet = Fleet::start(database, &[]).await;
        fleet.osmand("id=van-1&timestamp=1766570000&lat=1&lon=1").await;
        fleet.osmand("id=van-1&timestamp=1766560000&lat=2&lon=2").await;
        database.wait_for("SELECT count(*) FROM tc_positions", 2).await;
        let latest = "SELECT p.latitude, d.positiontime FROM tc_devices d JOIN tc_positions p ON p.id = d.positionid";
        assert_eq!(database.rows(latest).await[0]["latitude"], 1);
        fleet.app.stop().await;
    }

    async fn unknown_devices_are_refused_or_registered(database) {
        let fleet = Fleet::start(database, &[]).await;
        assert_eq!(fleet.osmand("id=nobody&lat=1&lon=1").await, 400);
        assert_eq!(database.count("SELECT count(*) FROM tc_devices").await, 0);
        fleet.app.stop().await;

        let register = [("DATABASE_REGISTER_UNKNOWN", "true"), ("DATABASE_REGISTER_UNKNOWN_REGEX", "[0-9]{4}")];
        let fleet = Fleet::start(database, &register).await;
        assert_eq!(fleet.osmand("id=12345&lat=1&lon=1").await, 400);
        assert_eq!(fleet.osmand("id=1234&lat=1&lon=1").await, 200);
        database.wait_for("SELECT count(*) FROM tc_positions", 1).await;
        let device = &database.rows("SELECT name, uniqueid, category, tenantid FROM tc_devices").await[0];
        assert_eq!(*device, json!({"name": "1234", "uniqueid": "1234", "category": null, "tenantid": 1}));
        fleet.app.stop().await;
    }

    async fn a_new_device_works_as_soon_as_the_api_adds_it(database) {
        let fleet = Fleet::start(database, &[]).await;
        assert_eq!(fleet.osmand("id=van-1&lat=1&lon=1").await, 400);
        database.run(USERS).await;
        // The server hears about the change a moment later.
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(fleet.osmand("id=van-1&lat=1&lon=1").await, 200);
        fleet.app.stop().await;
    }

    async fn events_go_to_browsers_and_to_the_jobs(database) {
        database.run(USERS).await;
        database.run("INSERT INTO tc_notifications (id, type, always, notificators) VALUES
            (1, 'alarm', false, 'web,mail,telegram'), (2, 'ignitionOn', true, 'web');
            UPDATE tc_notifications SET attributes = '{\"alarms\": \"sos\"}' WHERE id = 1;
            INSERT INTO tc_user_notification (userid, notificationid) VALUES (1, 1), (1, 2);
            INSERT INTO tc_device_notification (deviceid, notificationid) VALUES (1, 1);").await;
        let (url, mut accepted) = web_stub().await;
        let variables = [("INNGEST_EVENT_URL", url.as_str())];
        let fleet = Fleet::start(database, &variables).await;
        let mut browser = fleet.browser(&database.sign_in(1, 1).await).await;

        fleet.osmand("id=van-1&lat=1&lon=1&alarm=sos").await;
        let events = browser.wait_for("events").await;
        assert_eq!((&events[0]["type"], &events[0]["deviceId"]), (&json!("alarm"), &json!(1)));
        assert_eq!(events[0]["attributes"]["alarm"], "sos");
        let message = events[0]["attributes"]["message"].as_str().unwrap();
        assert!(message.starts_with("Van"), "{message}");

        let sent: Json = serde_json::from_str(&accepted.recv().await.unwrap().body).unwrap();
        assert_eq!((sent.as_array().unwrap().len(), &sent[0]["name"]), (1, &json!("fleet/notification.requested")));
        let data = &sent[0]["data"];
        assert_eq!((&data["tenantId"], &data["notificationId"]), (&json!(1), &json!(1)));
        assert_eq!((&data["userIds"], &data["notificators"]), (&json!([1]), &json!(["mail", "telegram"])));
        assert_eq!((&data["event"]["type"], &data["eventId"]), (&json!("alarm"), &events[0]["id"]));
        assert_eq!(data["position"]["latitude"], 1.0);
        database.wait_for("SELECT count(*) FROM fleet_outbox", 0).await;
        let stored = database.rows("SELECT id, type, deviceid, positionid FROM tc_events WHERE type = 'alarm'").await;
        assert_eq!((&stored[0]["id"], &stored[0]["positionid"]), (&events[0]["id"], &data["position"]["id"]));
        fleet.app.stop().await;
    }

    async fn the_outbox_tries_again(database) {
        database.run(USERS).await;
        database.run("INSERT INTO tc_notifications (id, type, always, notificators, attributes)
            VALUES (1, 'alarm', true, 'mail', '{\"alarms\": \"sos\"}');
            INSERT INTO tc_user_notification (userid, notificationid) VALUES (1, 1);").await;
        // Nobody listens there.
        let url = format!("http://127.0.0.1:{}/", crate::support::free_port());
        let fleet = Fleet::start(database, &[("INNGEST_EVENT_URL", &url)]).await;
        fleet.osmand("id=van-1&lat=1&lon=1&alarm=sos").await;
        database.wait_for("SELECT count(*) FROM fleet_outbox WHERE attempts > 0 AND nextattemptat > now() AND lasterror IS NOT NULL", 1).await;
        fleet.app.stop().await;

        let (url, mut accepted) = web_stub().await;
        database.run("UPDATE fleet_outbox SET nextattemptat = now()").await;
        let fleet = Fleet::start(database, &[("INNGEST_EVENT_URL", &url)]).await;
        assert!(accepted.recv().await.unwrap().body.contains(r#""type":"alarm""#));
        database.wait_for("SELECT count(*) FROM fleet_outbox", 0).await;
        fleet.app.stop().await;
    }

    async fn tenants_see_nothing_of_each_other(database) {
        database.run(USERS).await;
        database.run("INSERT INTO fleet_tenants (id, name) VALUES (2, 'Other')").await;
        database.run_as(2, "INSERT INTO tc_servers (tenantid) VALUES (2);
            INSERT INTO tc_users (id, name, email, administrator) VALUES (2, 'Bob', 'bob@fleet.test', true);
            INSERT INTO tc_devices (id, name, uniqueid) VALUES (2, 'Car', 'car-2');
            INSERT INTO tc_user_device (userid, deviceid) VALUES (2, 2);
            INSERT INTO tc_notifications (id, type, always, notificators) VALUES (2, 'alarm', true, 'web');
            INSERT INTO tc_user_notification (userid, notificationid) VALUES (2, 2);").await;
        let fleet = Fleet::start(database, &[]).await;
        let mut other = fleet.browser(&database.sign_in(2, 2).await).await;
        other.wait_for("positions").await;
        fleet.osmand("id=van-1&lat=1&lon=1&alarm=sos").await;
        database.wait_for("SELECT count(*) FROM tc_events WHERE type = 'alarm' AND tenantid = 1", 1).await;
        assert!(other.next(Duration::from_millis(300)).await.is_none(), "a message of another tenant");
        fleet.osmand("id=car-2&lat=1&lon=1").await;
        assert_eq!(other.wait_for("positions").await[0]["deviceId"], 2);
        assert_eq!(database.count("SELECT count(*) FROM tc_positions WHERE tenantid = 2").await, 1);
        fleet.app.stop().await;
    }

    async fn accumulators_repeat_the_latest_position(database) {
        database.run(USERS).await;
        let fleet = Fleet::start(database, &[]).await;
        fleet.osmand("id=van-1&timestamp=1766570000&lat=1&lon=1").await;
        database.wait_for("SELECT count(*) FROM tc_positions", 1).await;
        let body = json!({"deviceId": 1, "totalDistance": 5000.0, "hours": 3_600_000});
        let response = fleet.internal("POST", "/internal/devices/1/accumulators").json(&body).send().await.unwrap();
        assert_eq!(response.status(), 204);
        let latest = "SELECT p.attributes, p.latitude FROM tc_devices d JOIN tc_positions p ON p.id = d.positionid";
        let latest = &database.rows(latest).await[0];
        assert_eq!((&latest["attributes"]["totalDistance"], &latest["latitude"]), (&json!(5000.0), &json!(1)));

        let test = json!({"id": 0, "attribute": "x", "type": "number", "expression": "totalDistance / 1000"});
        let (status, answer) = fleet.internal_json("POST", "/internal/attributes/test?deviceId=1", Some(test)).await;
        assert_eq!((status, &answer["result"]), (200, &json!(5.0)));
        fleet.app.stop().await;
    }

    async fn statistics_are_counted_by_tenant(database) {
        database.run(USERS).await;
        let fleet = Fleet::start(database, &[]).await;
        fleet.osmand("id=van-1&lat=1&lon=1").await;
        database.wait_for("SELECT count(*) FROM tc_positions", 1).await;
        let (_, report) = fleet.internal_json("GET", "/internal/statistics", None).await;
        assert_eq!((&report["messagesReceived"], &report["messagesStored"]), (&json!(1), &json!(1)), "{report}");
        assert_eq!((&report["tenants"][0]["tenantId"], &report["activeDevices"]), (&json!(1), &json!(1)), "{report}");
        fleet.app.stop().await;
    }
}
