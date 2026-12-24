use std::sync::Arc;
use std::time::Duration;

use rustls::pki_types::{CertificateDer, ServerName};
use rustls::{ClientConfig, RootCertStore};
use tokio::io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::{TcpStream, UdpSocket};
use tokio_rustls::TlsConnector;

use crate::database_test;
use crate::support::{Fleet, free_port, protocols};

const DEVICES: &str = "INSERT INTO tc_devices (id, name, uniqueid) VALUES (1, 'Van', 'van-1'), (2, 'Car', 'car-2')";

async fn say(connection: &mut BufReader<TcpStream>, line: &str) -> Option<String> {
    connection.write_all(line.as_bytes()).await.ok()?;
    let mut answer = String::new();
    let read = tokio::time::timeout(Duration::from_secs(5), connection.read_line(&mut answer)).await;
    (read.ok()?.ok()? > 0).then_some(answer)
}

database_test! {
    async fn one_bad_message_ends_only_its_connection(database) {
        database.run(DEVICES).await;
        let port = free_port();
        let variables = [("DEMO_PORT", &*port.to_string()), ("EVENT_STATUS_ENABLE", "true")];
        let fleet = Fleet::start_with(database, protocols(), &variables).await;
        let connect = async || BufReader::new(TcpStream::connect(("127.0.0.1", port)).await.unwrap());
        let (mut good, mut bad) = (connect().await, connect().await);
        assert_eq!(say(&mut good, "van-1,1,1\n").await.as_deref(), Some("ok\n"));
        assert_eq!(say(&mut bad, "panic\n").await, None);
        assert_eq!(say(&mut good, "van-1,2,2\n").await.as_deref(), Some("ok\n"));
        database.wait_for("SELECT count(*) FROM tc_positions", 2).await;

        // The status follows the connection.
        database.wait_for("SELECT count(*) FROM tc_devices WHERE status = 'online'", 1).await;
        drop(good);
        database.wait_for("SELECT count(*) FROM tc_devices WHERE status = 'offline'", 1).await;
        database.wait_for("SELECT count(*) FROM tc_events WHERE type = 'deviceOffline'", 1).await;
        fleet.app.stop().await;
    }

    async fn an_endless_crash_report_ends_the_connection(database) {
        database.run("INSERT INTO tc_devices (id, name, uniqueid) VALUES (1, 'Van', '1234567890')").await;
        let port = free_port();
        let fleet = Fleet::start_with(database, protocols(), &[("SUNTECH_PORT", &port.to_string())]).await;
        let mut connection = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let part = format!("CRR;1234567890;001;999;{}\r", "a".repeat(990));
        for _ in 0..50 {
            if connection.write_all(part.as_bytes()).await.is_err() {
                break;
            }
        }
        let read = tokio::time::timeout(Duration::from_secs(5), connection.read(&mut [0; 10])).await;
        assert!(!matches!(read.expect("the connection stays open"), Ok(1..)));
        fleet.app.stop().await;
    }

    async fn udp_devices_are_told_apart(database) {
        database.run(DEVICES).await;
        let port = free_port();
        let fleet = Fleet::start_with(database, protocols(), &[("DEMO_PORT", &port.to_string())]).await;
        let mut buffer = [0; 100];
        for (id, latitude) in [("van-1", 1), ("car-2", 2)] {
            let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
            socket.send_to(format!("{id},{latitude},1").as_bytes(), ("127.0.0.1", port)).await.unwrap();
            let (length, _) =
                tokio::time::timeout(Duration::from_secs(5), socket.recv_from(&mut buffer)).await.unwrap().unwrap();
            assert_eq!(&buffer[..length], b"ok\n");
        }
        database.wait_for("SELECT count(*) FROM tc_positions WHERE deviceid = latitude", 2).await;
        fleet.app.stop().await;
    }

    async fn speaks_tls(database) {
        database.run(DEVICES).await;
        let folder = tempfile::tempdir().unwrap();
        let certified = rcgen::generate_simple_self_signed(["localhost".to_owned()]).unwrap();
        let (certificate, key) = (folder.path().join("cert.pem"), folder.path().join("key.pem"));
        std::fs::write(&certificate, certified.cert.pem()).unwrap();
        std::fs::write(&key, certified.signing_key.serialize_pem()).unwrap();
        let port = free_port();
        let variables = [
            ("DEMO_PORT", port.to_string()),
            ("DEMO_SSL", "true".to_owned()),
            ("FLEET_TLS_CERT", certificate.to_str().unwrap().to_owned()),
            ("FLEET_TLS_KEY", key.to_str().unwrap().to_owned()),
        ];
        let variables = variables.each_ref().map(|(name, value)| (*name, value.as_str()));
        let fleet = Fleet::start_with(database, protocols(), &variables).await;

        let mut roots = RootCertStore::empty();
        roots.add(CertificateDer::from(certified.cert.der().to_vec())).unwrap();
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = ClientConfig::builder_with_provider(provider).with_safe_default_protocol_versions().unwrap();
        let connector = TlsConnector::from(Arc::new(config.with_root_certificates(roots).with_no_client_auth()));
        let stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let mut stream = connector.connect(ServerName::try_from("localhost").unwrap(), stream).await.unwrap();
        stream.write_all(b"van-1,1,1\n").await.unwrap();
        let mut answer = [0; 3];
        stream.read_exact(&mut answer).await.unwrap();
        assert_eq!(&answer, b"ok\n");
        fleet.app.stop().await;
    }

    async fn ports_follow_the_protocol_settings(database) {
        let (first, second, osmand) = (free_port(), free_port(), free_port().to_string());
        let fleet = Fleet::start_with(database, protocols(), &[("DEMO_PORT", &first.to_string()), ("OSMAND_PORT", &osmand)]).await;
        let open = async |port: u16| TcpStream::connect(("127.0.0.1", port)).await.is_ok();
        assert!(open(first).await);
        let change = format!("UPDATE tc_protocols SET port = {second} WHERE protocol = 'demo'");
        database.run(&change).await;
        for _ in 0..100 {
            if open(second).await { break }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(open(second).await && !open(first).await);
        database.run("UPDATE tc_protocols SET transport = 'UDP' WHERE protocol = 'demo'").await;
        for _ in 0..100 {
            if !open(second).await { break }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(!open(second).await);
        fleet.app.stop().await;

        // The choice survives a restart, unless the configuration says something new.
        let fleet = Fleet::start_with(database, protocols(), &[("DEMO_PORT", &first.to_string()), ("OSMAND_PORT", &osmand)]).await;
        assert!(!open(first).await && !open(second).await);
        fleet.app.stop().await;
        let fleet = Fleet::start_with(database, protocols(), &[("DEMO_PORT", &second.to_string()), ("OSMAND_PORT", &osmand)]).await;
        assert!(open(second).await);
        fleet.app.stop().await;
    }

    async fn an_address_has_a_limited_number_of_connections(database) {
        database.run(DEVICES).await;
        let port = free_port();
        let variables = [("DEMO_PORT", &*port.to_string()), ("FLEET_MAX_CONNECTIONS_PER_ADDRESS", "1")];
        let fleet = Fleet::start_with(database, protocols(), &variables).await;
        let connect = async || BufReader::new(TcpStream::connect(("127.0.0.1", port)).await.unwrap());
        let mut first = connect().await;
        assert_eq!(say(&mut first, "van-1\n").await.as_deref(), Some("ok\n"));
        assert_eq!(say(&mut connect().await, "car-2\n").await, None);
        drop(first);
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(say(&mut connect().await, "car-2\n").await.as_deref(), Some("ok\n"));
        fleet.app.stop().await;
    }
}
