# fleet-providers

Everything the Fleet server asks of outside services, ported from Traccar 6.18.1. Settings keep Traccar's names. Every `from_config` returns `None` when a feature is off or something it needs is missing, and logs which setting. Build all of them inside a tokio runtime.

```rust
let providers = Providers::from_config(&config, Some(Arc::new(move || statistics.geocoder_request())));
// `Providers` implements `fleet_processing::Lookups`. `providers.geocoder` also serves on-request geocoding.

let sms = sms::from_config(&config);                          // Option<Arc<dyn SmsClient>>
let positions = PositionForwarding::from_config(&config);     // with forward.retry.*
let events = forward::events_from_config(&config);            // Option<Arc<dyn EventForwarder>>
let network = NetworkForwarder::from_config(&config);         // server.forward
let inngest = InngestClient::from_config(&config);
let axiom = axiom::from_config(&config, "fleet-server");      // Option<(AxiomLayer, AxiomHandle)>

positions.send(Arc::new(PositionData::new(position, &directory)?));      // returns at once, logs failures
tokio::spawn(events.forward(EventData::new(event, position, &directory)));
if network.accepts("gt06") { network.forward(peer, local_port, false, &bytes) }
```

| Module | Traccar | Settings |
| --- | --- | --- |
| `geocoder` | 24 services, address format, cache | `geocoder.*` |
| `geolocation` | `google`, `universal`, `opencellid`, `unwired` | `geolocation.*` |
| `speed_limit` | `overpass` | `speedLimit.*` |
| `map_matcher` | `traccar` | `mapMatcher.*` |
| `sms` | any HTTP service, or Amazon SNS | `sms.http.*`, `sms.aws.*` |
| `forward` | `url`, `json`, `amqp`, `kafka`, `mqtt`, `redis`, `wialon`; events: `json`, `amqp`, `kafka`, `mqtt` | `forward.*`, `event.forward.*` |
| `forward::NetworkForwarder` | copy of raw device data | `server.forward`, `server.forward.*` |
| `inngest` | Fleet only | `INNGEST_EVENT_URL`, `INNGEST_DEV`, `INNGEST_EVENT_KEY` |
| `axiom` | Fleet only | `AXIOM_TOKEN`, `AXIOM_DATASET`, `AXIOM_URL` |

HTTP requests use `client.connectTimeout` and `client.readTimeout`. Error texts never contain request addresses, because most of them carry an API key.

## Message brokers

Kafka, AMQP, MQTT and Redis share one queue design (`forward/queue.rs`): messages keep the order of the calls, up to 1,000 wait, more are refused, and a lost connection is opened again. A message counts as sent when the broker has confirmed it, so after a failure a message can arrive twice.

| Type | Address | TLS |
| --- | --- | --- |
| `amqp` | `amqp://user:password@host:5672/vhost` | `amqps://` |
| `kafka` | `host:9092,host:9092` | `ssl://host:9093` |
| `mqtt` | `mqtt://user:password@host:1883` | `mqtts://` |
| `redis` | `redis://user:password@host:6379/0` | `rediss://` |

All of them trust the Mozilla roots. For a private certificate authority, set `SSL_CERT_FILE` to its PEM file.

## Differences from Traccar

- Traccar ships a shared LocationIQ key and uses it by default. Fleet doesn't, so addresses stay off until `geocoder.key` is set, or another `geocoder.type`.
- A service that can't work without a key or an address stays off. Traccar sends requests with the word `null`.
- An SMS that Amazon SNS refuses is reported as an error. Traccar logs it and reports success.
- Message brokers confirm each message. Traccar reports success for Kafka and AMQP before the broker has the message.
- One Redis connection is kept open. Traccar opens one for each position.
- A position that lacks a value for a placeholder, such as `{address}`, fails once and isn't tried again.
- A `Content-Type` in `forward.header` is recognised in any case.
- Wialon IPS 2.0 and its compression are left out. Traccar has code for them, but no setting that reaches it.

## Tests

`cargo test -p fleet-providers` needs no network. `vectors/providers.json` holds requests, recorded answers and what Traccar's own classes did with them: addresses, headers, bodies and results. `tools/Golden.java` fills it in; its header shows how to run it.

`tests/brokers.rs` talks to real brokers and is ignored by default. `tests/brokers.sh` starts Redis, RabbitMQ, Mosquitto and Kafka in Docker, one at a time, and runs it, including a restart of each broker and a TLS connection.
