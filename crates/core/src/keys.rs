// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2019 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Every configuration key of Traccar, with its default.

use crate::config::{Key, Kind, scope};

/// Network interface for the protocol.
pub const PROTOCOL_ADDRESS: Key = Key::new(".address", Kind::String, scope::CONFIG, None);

/// Port number for the protocol.
pub const PROTOCOL_PORT: Key = Key::new(".port", Kind::Int, scope::CONFIG, None);

/// List of devices for polling protocols.
pub const PROTOCOL_DEVICES: Key = Key::new(".devices", Kind::String, scope::CONFIG, None);

/// Polling interval in seconds.
pub const PROTOCOL_INTERVAL: Key = Key::new(".interval", Kind::Long, scope::CONFIG, None);

/// Enable SSL support for the protocol.
pub const PROTOCOL_SSL: Key = Key::new(".ssl", Kind::Bool, scope::CONFIG, None);

/// Connection timeout value in seconds.
pub const PROTOCOL_TIMEOUT: Key = Key::new(".timeout", Kind::Int, scope::CONFIG, None);

/// Device password.
pub const DEVICE_PASSWORD: Key = Key::new("devicePassword", Kind::String, scope::DEVICE, None);

/// Device password.
pub const PROTOCOL_DEVICE_PASSWORD: Key = Key::new(".devicePassword", Kind::String, scope::CONFIG, None);

/// Default protocol mask to use.
pub const PROTOCOL_MASK: Key = Key::new(".mask", Kind::Int, scope::CONFIG, None);

/// Custom message length.
pub const PROTOCOL_MESSAGE_LENGTH: Key = Key::new(".messageLength", Kind::Int, scope::CONFIG, None);

/// Enable extended functionality for the protocol.
pub const PROTOCOL_EXTENDED: Key = Key::new(".extended", Kind::Bool, scope::CONFIG, None);

/// Decode string as UTF8 instead of ASCII.
pub const PROTOCOL_UTF8: Key = Key::new(".utf8", Kind::Bool, scope::CONFIG, None);

/// Enable CAN decoding for the protocol.
pub const PROTOCOL_CAN: Key = Key::new(".can", Kind::Bool, scope::CONFIG, None);

/// Indicates whether server acknowledgment is required.
pub const PROTOCOL_ACK: Key = Key::new(".ack", Kind::Bool, scope::CONFIG | scope::DEVICE, Some("false"));

/// Ignore device-reported fix time.
pub const PROTOCOL_IGNORE_FIX_TIME: Key = Key::new(".ignoreFixTime", Kind::Bool, scope::CONFIG, None);

/// Decode additional TK103 attributes.
pub const PROTOCOL_DECODE_LOW: Key = Key::new(".decodeLow", Kind::Bool, scope::CONFIG, None);

/// Use long date format for Atrack protocol.
pub const PROTOCOL_LONG_DATE: Key = Key::new(".longDate", Kind::Bool, scope::CONFIG, None);

/// Use decimal fuel value format for Atrack protocol.
pub const PROTOCOL_DECIMAL_FUEL: Key = Key::new(".decimalFuel", Kind::Bool, scope::CONFIG, None);

/// Indicates additional custom attributes for Atrack protocol.
pub const PROTOCOL_CUSTOM: Key = Key::new(".custom", Kind::Bool, scope::CONFIG, None);

/// Custom format string for Atrack protocol.
pub const PROTOCOL_FORM: Key = Key::new(".form", Kind::String, scope::CONFIG, None);

/// Frame mask for Atrack protocol.
pub const PROTOCOL_FRAME_MASK: Key = Key::new(".frameMask", Kind::Int, scope::CONFIG, None);

/// Protocol configuration.
pub const PROTOCOL_CONFIG: Key = Key::new(".config", Kind::String, scope::CONFIG, None);

/// Alarm mapping for Atrack protocol.
pub const PROTOCOL_ALARM_MAP: Key = Key::new(".alarmMap", Kind::String, scope::CONFIG, None);

/// Indicates whether TAIP protocol should have prefixes for messages.
pub const PROTOCOL_PREFIX: Key = Key::new(".prefix", Kind::Bool, scope::CONFIG, None);

/// Some devices require server address confirmation.
pub const PROTOCOL_SERVER: Key = Key::new(".server", Kind::String, scope::CONFIG, None);

/// Speed units for the protocol.
pub const PROTOCOL_SPEED: Key = Key::new(".speed", Kind::String, scope::CONFIG, None);

/// Custom format string 0 for GlobalSat protocol.
pub const PROTOCOL_FORMAT_0: Key = Key::new(".format0", Kind::String, scope::CONFIG, Some("TSPRXAB27GHKLMnaicz*U!"));

/// Custom format string 1 for GlobalSat protocol.
pub const PROTOCOL_FORMAT_1: Key = Key::new(".format1", Kind::String, scope::CONFIG, Some("SARY*U!"));

/// Custom report columns for Genx protocol.
pub const PROTOCOL_REPORT_COLUMNS: Key = Key::new(".reportColumns", Kind::String, scope::CONFIG, Some("1,2,3,4"));

/// Protocol type for Suntech.
pub const PROTOCOL_TYPE: Key = Key::new("suntech.protocolType", Kind::Int, scope::CONFIG | scope::DEVICE, None);

/// Suntech HBM configuration value.
pub const PROTOCOL_HBM: Key = Key::new("suntech.hbm", Kind::Int, scope::CONFIG | scope::DEVICE, None);

/// Format includes ADC value.
pub const PROTOCOL_INCLUDE_ADC: Key = Key::new(".includeAdc", Kind::Bool, scope::CONFIG | scope::DEVICE, None);

/// Format includes RPM value.
pub const PROTOCOL_INCLUDE_RPM: Key = Key::new(".includeRpm", Kind::Bool, scope::CONFIG | scope::DEVICE, None);

/// Format includes temperature values.
pub const PROTOCOL_INCLUDE_TEMPERATURE: Key = Key::new(".includeTemp", Kind::Bool, scope::CONFIG | scope::DEVICE, None);

/// Disable commands for the protocol.
pub const PROTOCOL_DISABLE_COMMANDS: Key = Key::new(".disableCommands", Kind::Bool, scope::CONFIG, None);

/// Protocol format.
pub const PROTOCOL_FORMAT: Key = Key::new(".format", Kind::String, scope::CONFIG | scope::DEVICE, None);

/// Protocol date format.
pub const PROTOCOL_DATE_FORMAT: Key = Key::new(".dateFormat", Kind::String, scope::DEVICE, None);

/// Device time zone.
pub const DECODER_TIMEZONE: Key = Key::new("decoder.timezone", Kind::String, scope::CONFIG | scope::DEVICE, None);

/// ORBCOMM API access id.
pub const ORBCOMM_ACCESS_ID: Key = Key::new("orbcomm.accessId", Kind::String, scope::CONFIG, None);

/// ORBCOMM API password.
pub const ORBCOMM_PASSWORD: Key = Key::new("orbcomm.password", Kind::String, scope::CONFIG, None);

/// Smartcar management token used for webhook verification.
pub const SMARTCAR_MANAGEMENT_TOKEN: Key = Key::new("smartcar.managementToken", Kind::String, scope::CONFIG, None);

/// Minimum accuracy to include.
pub const OSMAND_MIN_ACCURACY: Key = Key::new("osmand.minAccuracy", Kind::Double, scope::CONFIG, Some("10.0"));

/// Use alternative format for the protocol of commands.
pub const PROTOCOL_ALTERNATIVE: Key =
    Key::new(".alternative", Kind::Bool, scope::CONFIG | scope::DEVICE, Some("false"));

/// Protocol format includes a language field.
pub const PROTOCOL_LANGUAGE: Key = Key::new(".language", Kind::Bool, scope::CONFIG | scope::DEVICE, Some("false"));

/// If not zero, enable buffering of incoming data to handle ordering locations.
pub const SERVER_BUFFERING_THRESHOLD: Key =
    Key::new("server.buffering.threshold", Kind::Long, scope::CONFIG, Some("3000"));

/// Server wide connection timeout value in seconds.
pub const SERVER_TIMEOUT: Key = Key::new("server.timeout", Kind::Int, scope::CONFIG, Some("1800"));

/// Send device responses immediately before writing it in the database.
pub const SERVER_DELAY_ACKNOWLEDGEMENT: Key = Key::new("server.delayAcknowledgement", Kind::Bool, scope::CONFIG, None);

/// Number of Netty boss threads.
pub const SERVER_NETTY_BOSS_THREADS: Key = Key::new("server.nettyBossThreads", Kind::Int, scope::CONFIG, Some("0"));

/// Number of Netty worker threads.
pub const SERVER_NETTY_WORKER_THREADS: Key = Key::new("server.nettyThreads", Kind::Int, scope::CONFIG, Some("0"));

/// Address for uploading aggregated anonymous usage statistics.
pub const SERVER_STATISTICS: Key =
    Key::new("server.statistics", Kind::String, scope::CONFIG, Some("https://www.traccar.org/analytics/"));

/// Fuel drop threshold value.
pub const EVENT_FUEL_DROP_THRESHOLD: Key =
    Key::new("fuelDropThreshold", Kind::Double, scope::SERVER | scope::DEVICE, Some("0.0"));

/// Fuel increase threshold value.
pub const EVENT_FUEL_INCREASE_THRESHOLD: Key =
    Key::new("fuelIncreaseThreshold", Kind::Double, scope::SERVER | scope::DEVICE, Some("0.0"));

/// Device fuel tank capacity in liters.
pub const FUEL_CAPACITY: Key = Key::new("fuelCapacity", Kind::String, scope::DEVICE, None);

/// Speed limit value in knots.
pub const EVENT_OVERSPEED_LIMIT: Key = Key::new("speedLimit", Kind::Double, scope::SERVER | scope::DEVICE, Some("0.0"));

/// Distance in meters at which a linked device entering this range triggers a proximity enter event.
pub const EVENT_PROXIMITY_ENTER_DISTANCE: Key =
    Key::new("proximityEnterDistance", Kind::Double, scope::DEVICE, Some("0.0"));

/// Distance in meters at which a linked device leaving this range triggers a proximity exit event.
pub const EVENT_PROXIMITY_EXIT_DISTANCE: Key =
    Key::new("proximityExitDistance", Kind::Double, scope::DEVICE, Some("0.0"));

/// Distance in meters that defines "near" for the unaccompanied motion event.
pub const EVENT_UNACCOMPANIED_DISTANCE: Key =
    Key::new("unaccompaniedDistance", Kind::Double, scope::DEVICE, Some("0.0"));

/// Disable device sharing on the server.
pub const DEVICE_SHARE_DISABLE: Key = Key::new("disableShare", Kind::Bool, scope::SERVER, None);

/// Speed limit threshold multiplier.
pub const EVENT_OVERSPEED_THRESHOLD_MULTIPLIER: Key =
    Key::new("event.overspeed.thresholdMultiplier", Kind::Double, scope::CONFIG, Some("1.0"));

/// Minimal overspeed duration to trigger the event.
pub const EVENT_OVERSPEED_MINIMAL_DURATION: Key =
    Key::new("event.overspeed.minimalDuration", Kind::Long, scope::CONFIG, None);

/// Relevant only for geofence speed limits.
pub const EVENT_OVERSPEED_PREFER_LOWEST: Key =
    Key::new("event.overspeed.preferLowest", Kind::Bool, scope::CONFIG, None);

/// Check the straight line segment between consecutive positions for geofence boundary crossings, so a visit is detected even if no position was received inside the geofence (e.g.
pub const EVENT_GEOFENCE_SEGMENT_CROSSING: Key =
    Key::new("event.geofence.segmentCrossing", Kind::Bool, scope::CONFIG, Some("false"));

/// Driver behavior acceleration threshold.
pub const EVENT_BEHAVIOR_ACCELERATION_THRESHOLD: Key =
    Key::new("event.behavior.accelerationThreshold", Kind::Double, scope::CONFIG, None);

/// Driver behavior braking threshold.
pub const EVENT_BEHAVIOR_BRAKING_THRESHOLD: Key =
    Key::new("event.behavior.brakingThreshold", Kind::Double, scope::CONFIG, None);

/// Do not generate an alert event if the same alert was present in the last known location.
pub const EVENT_IGNORE_DUPLICATE_ALERTS: Key =
    Key::new("event.ignoreDuplicateAlerts", Kind::Bool, scope::CONFIG, Some("true"));

/// Generate device connection status events (deviceOnline, deviceOffline, deviceUnknown) on status changes.
pub const EVENT_STATUS_ENABLE: Key =
    Key::new("event.status.enable", Kind::Bool, scope::CONFIG | scope::DEVICE, Some("false"));

/// If the speed is above specified value, the object is considered to be in motion.
pub const EVENT_MOTION_SPEED_THRESHOLD: Key =
    Key::new("event.motion.speedThreshold", Kind::Double, scope::CONFIG | scope::DEVICE, Some("0.01"));

/// Enable in-memory database instead of an SQL database.
pub const DATABASE_MEMORY: Key = Key::new("database.memory", Kind::Bool, scope::CONFIG, None);

/// Path to the database driver JAR file.
pub const DATABASE_DRIVER_FILE: Key = Key::new("database.driverFile", Kind::String, scope::CONFIG, None);

/// Database driver Java class.
pub const DATABASE_DRIVER: Key = Key::new("database.driver", Kind::String, scope::CONFIG, None);

/// Database connection URL.
pub const DATABASE_URL: Key = Key::new("database.url", Kind::String, scope::CONFIG, None);

/// Database user name.
pub const DATABASE_USER: Key = Key::new("database.user", Kind::String, scope::CONFIG, None);

/// Database user password.
pub const DATABASE_PASSWORD: Key = Key::new("database.password", Kind::String, scope::CONFIG, None);

/// Path to Liquibase master changelog file.
pub const DATABASE_CHANGELOG: Key =
    Key::new("database.changelog", Kind::String, scope::CONFIG, Some("./schema/changelog-master.xml"));

/// Database connection pool size.
pub const DATABASE_MAX_POOL_SIZE: Key = Key::new("database.maxPoolSize", Kind::Int, scope::CONFIG, Some("20"));

/// Number of rows fetched per round trip for streamed queries (position history and exports).
pub const DATABASE_STREAM_FETCH_SIZE: Key =
    Key::new("database.streamFetchSize", Kind::Int, scope::CONFIG, Some("1000"));

/// SQL query to check connection status.
pub const DATABASE_CHECK_CONNECTION: Key =
    Key::new("database.checkConnection", Kind::String, scope::CONFIG, Some("SELECT 1"));

/// Store original HEX or string data as "raw" attribute in the corresponding position.
pub const DATABASE_SAVE_ORIGINAL: Key = Key::new("database.saveOriginal", Kind::Bool, scope::CONFIG, None);

/// Automatically register unknown devices in the database.
pub const DATABASE_REGISTER_UNKNOWN: Key = Key::new("database.registerUnknown", Kind::Bool, scope::CONFIG, None);

/// Default category for auto-registered devices.
pub const DATABASE_REGISTER_UNKNOWN_DEFAULT_CATEGORY: Key =
    Key::new("database.registerUnknown.defaultCategory", Kind::String, scope::CONFIG, None);

/// The group id assigned to auto-registered devices.
pub const DATABASE_REGISTER_UNKNOWN_DEFAULT_GROUP_ID: Key =
    Key::new("database.registerUnknown.defaultGroupId", Kind::Long, scope::CONFIG, None);

/// Automatically register unknown devices with regex filter.
pub const DATABASE_REGISTER_UNKNOWN_REGEX: Key =
    Key::new("database.registerUnknown.regex", Kind::String, scope::CONFIG, Some("\\w{3,15}"));

/// Limit latest position and device position cache queries to a certain time period in seconds.
pub const DATABASE_POSITION_PERIOD: Key =
    Key::new("database.positionPeriod", Kind::Long, scope::CONFIG, Some("7776000"));

/// Store empty messages as positions.
pub const DATABASE_SAVE_EMPTY: Key = Key::new("database.saveEmpty", Kind::Bool, scope::CONFIG, None);

/// Maximum lifetime in milliseconds of a connection in the pool.
pub const DATABASE_MAX_LIFETIME: Key = Key::new("database.maxLifetime", Kind::Int, scope::CONFIG, None);

/// Flush interval for position inserts in milliseconds.
pub const DATABASE_POSITION_BATCH_INTERVAL: Key =
    Key::new("database.positionBatchInterval", Kind::Long, scope::CONFIG, Some("100"));

/// Maximum number of positions written in a single batch.
pub const DATABASE_POSITION_BATCH_SIZE: Key =
    Key::new("database.positionBatchSize", Kind::Int, scope::CONFIG, Some("100"));

/// Maximum number of concurrent position batch writers.
pub const DATABASE_POSITION_BATCH_THREADS: Key =
    Key::new("database.positionBatchThreads", Kind::Int, scope::CONFIG, Some("4"));

/// Delay processing updates to device status and latest position by this many milliseconds, merging updates per device.
pub const DATABASE_DEVICE_UPDATE_INTERVAL: Key =
    Key::new("database.deviceUpdateInterval", Kind::Long, scope::CONFIG, Some("0"));

/// Device limit for self registered users.
pub const USERS_DEFAULT_DEVICE_LIMIT: Key = Key::new("users.defaultDeviceLimit", Kind::Int, scope::CONFIG, Some("-1"));

/// Default user expiration for self registered users.
pub const USERS_DEFAULT_EXPIRATION_DAYS: Key = Key::new("users.defaultExpirationDays", Kind::Int, scope::CONFIG, None);

/// LDAP server URL.
pub const LDAP_URL: Key = Key::new("ldap.url", Kind::String, scope::CONFIG, None);

/// LDAP server login.
pub const LDAP_USER: Key = Key::new("ldap.user", Kind::String, scope::CONFIG, None);

/// LDAP server password.
pub const LDAP_PASSWORD: Key = Key::new("ldap.password", Kind::String, scope::CONFIG, None);

/// Force LDAP authentication.
pub const LDAP_FORCE: Key = Key::new("ldap.force", Kind::Bool, scope::CONFIG, None);

/// LDAP user search base.
pub const LDAP_BASE: Key = Key::new("ldap.base", Kind::String, scope::CONFIG, None);

/// LDAP attribute used as user id.
pub const LDAP_ID_ATTRIBUTE: Key = Key::new("ldap.idAttribute", Kind::String, scope::CONFIG, Some("uid"));

/// LDAP attribute used as username.
pub const LDAP_NAME_ATTRIBUTE: Key = Key::new("ldap.nameAttribute", Kind::String, scope::CONFIG, Some("cn"));

/// LDAP attribute used as user email.
pub const LDAP_MAIN_ATTRIBUTE: Key = Key::new("ldap.mailAttribute", Kind::String, scope::CONFIG, Some("mail"));

/// LDAP custom search filter.
pub const LDAP_SEARCH_FILTER: Key = Key::new("ldap.searchFilter", Kind::String, scope::CONFIG, None);

/// LDAP custom admin search filter.
pub const LDAP_ADMIN_FILTER: Key = Key::new("ldap.adminFilter", Kind::String, scope::CONFIG, None);

/// LDAP admin user group.
pub const LDAP_ADMIN_GROUP: Key = Key::new("ldap.adminGroup", Kind::String, scope::CONFIG, None);

/// List of OpenID Connect clients for the built-in provider.
pub const OPENID_CLIENTS: Key = Key::new("openid.clients", Kind::String, scope::CONFIG | scope::USER, None);

/// Force OpenID Connect authentication.
pub const OPENID_FORCE: Key = Key::new("openid.force", Kind::Bool, scope::CONFIG, None);

/// Allow new users authenticated via OpenID Connect to be auto-created even when the server registration setting is disabled.
pub const OPENID_ALLOW_REGISTRATION: Key = Key::new("openid.allowRegistration", Kind::Bool, scope::CONFIG, None);

/// OpenID Connect Client ID.
pub const OPENID_CLIENT_ID: Key = Key::new("openid.clientId", Kind::String, scope::CONFIG, None);

/// OpenID Connect Client Secret.
pub const OPENID_CLIENT_SECRET: Key = Key::new("openid.clientSecret", Kind::String, scope::CONFIG, None);

/// OpenID Connect Issuer (Base) URL.
pub const OPENID_ISSUER_URL: Key = Key::new("openid.issuerUrl", Kind::String, scope::CONFIG, None);

/// OpenID Connect Authorization URL.
pub const OPENID_AUTH_URL: Key = Key::new("openid.authUrl", Kind::String, scope::CONFIG, None);

/// OpenID Connect Token URL.
pub const OPENID_TOKEN_URL: Key = Key::new("openid.tokenUrl", Kind::String, scope::CONFIG, None);

/// OpenID Connect User Info URL.
pub const OPENID_USERINFO_URL: Key = Key::new("openid.userInfoUrl", Kind::String, scope::CONFIG, None);

/// OpenID Connect group scope claim name.
pub const OPENID_GROUPS_CLAIM_NAME: Key =
    Key::new("openid.groupsClaimName", Kind::String, scope::CONFIG, Some("groups"));

/// OpenID Connect group to restrict access to.
pub const OPENID_ALLOW_GROUP: Key = Key::new("openid.allowGroup", Kind::String, scope::CONFIG, None);

/// OpenID Connect group to grant admin access.
pub const OPENID_ADMIN_GROUP: Key = Key::new("openid.adminGroup", Kind::String, scope::CONFIG, None);

/// If no data is reported by a device for the given amount of time, status changes from online to unknown.
pub const STATUS_TIMEOUT: Key = Key::new("status.timeout", Kind::Long, scope::CONFIG, Some("600"));

/// List of protocol names to ignore offline status.
pub const STATUS_IGNORE_OFFLINE: Key = Key::new("status.ignoreOffline", Kind::String, scope::CONFIG, None);

/// Path to the media folder.
pub const MEDIA_PATH: Key = Key::new("media.path", Kind::String, scope::CONFIG, Some("./media"));

/// Maximum size in bytes of a single media buffer (photo, audio or video) that a protocol decoder accumulates from a device.
pub const MEDIA_BUFFER_SIZE: Key = Key::new("media.bufferSize", Kind::Int, scope::CONFIG, Some("33554432"));

/// Optional parameter to specify a network interface for the web interface to bind to.
pub const WEB_ADDRESS: Key = Key::new("web.address", Kind::String, scope::CONFIG, None);

/// Web interface TCP port number.
pub const WEB_PORT: Key = Key::new("web.port", Kind::Int, scope::CONFIG, Some("8082"));

/// Path to the web app folder.
pub const WEB_PATH: Key = Key::new("web.path", Kind::String, scope::CONFIG, Some("./web"));

/// Path to a folder with overrides.
pub const WEB_OVERRIDE: Key = Key::new("web.override", Kind::String, scope::CONFIG, Some("./override"));

/// WebSocket connection timeout in milliseconds.
pub const WEB_TIMEOUT: Key = Key::new("web.timeout", Kind::Long, scope::CONFIG, Some("300000"));

/// Authentication session timeout in seconds.
pub const WEB_SESSION_TIMEOUT: Key = Key::new("web.sessionTimeout", Kind::Int, scope::CONFIG, None);

/// Enable database access console via '/console' URL.
pub const WEB_CONSOLE: Key = Key::new("web.console", Kind::Bool, scope::CONFIG, None);

/// Include stack traces in API error responses.
pub const WEB_SHOW_STACK_TRACES: Key = Key::new("web.showStackTraces", Kind::Bool, scope::CONFIG, Some("true"));

/// A token to log in as a virtual admin account.
pub const WEB_SERVICE_ACCOUNT_TOKEN: Key = Key::new("web.serviceAccountToken", Kind::String, scope::CONFIG, None);

/// Cross-origin resource sharing origin header value.
pub const WEB_ORIGIN: Key = Key::new("web.origin", Kind::String, scope::CONFIG, None);

/// Cache control header value.
pub const WEB_CACHE_CONTROL: Key =
    Key::new("web.cacheControl", Kind::String, scope::CONFIG, Some("max-age=3600,public"));

/// Path to localization files.
pub const WEB_LOCALIZATION_PATH: Key =
    Key::new("web.localizationPath", Kind::String, scope::CONFIG, Some("./templates/translations"));

/// Enable TOTP authentication on the server.
pub const WEB_TOTP_ENABLE: Key = Key::new("totpEnable", Kind::Bool, scope::SERVER, None);

/// Server attribute that indicates that TOTP authentication is required for new users.
pub const WEB_TOTP_FORCE: Key = Key::new("totpForce", Kind::Bool, scope::SERVER, None);

/// Host for raw data forwarding.
pub const SERVER_FORWARD: Key = Key::new("server.forward", Kind::String, scope::CONFIG, None);

/// Raw data forwarding TCP connect timeout in milliseconds.
pub const SERVER_FORWARD_CONNECT_TIMEOUT: Key =
    Key::new("server.forward.connectTimeout", Kind::Int, scope::CONFIG, Some("5000"));

/// Raw data forwarding TCP write timeout in milliseconds.
pub const SERVER_FORWARD_WRITE_TIMEOUT: Key =
    Key::new("server.forward.writeTimeout", Kind::Int, scope::CONFIG, Some("5000"));

/// List of protocols to forward raw data for.
pub const SERVER_FORWARD_PROTOCOLS: Key = Key::new("server.forward.protocols", Kind::String, scope::CONFIG, None);

/// Connect timeout for the shared HTTP client in milliseconds, used for notifications and other outgoing HTTP requests.
pub const CLIENT_CONNECT_TIMEOUT: Key = Key::new("client.connectTimeout", Kind::Int, scope::CONFIG, Some("5000"));

/// Read timeout for the shared HTTP client in milliseconds, used for notifications and other outgoing HTTP requests.
pub const CLIENT_READ_TIMEOUT: Key = Key::new("client.readTimeout", Kind::Int, scope::CONFIG, Some("5000"));

/// Position forwarding format.
pub const FORWARD_TYPE: Key = Key::new("forward.type", Kind::String, scope::CONFIG, Some("url"));

/// Position forwarding AMQP exchange.
pub const FORWARD_EXCHANGE: Key = Key::new("forward.exchange", Kind::String, scope::CONFIG, Some("traccar"));

/// Position forwarding Kafka topic or AMQP routing key.
pub const FORWARD_TOPIC: Key = Key::new("forward.topic", Kind::String, scope::CONFIG, Some("positions"));

/// URL to forward positions.
pub const FORWARD_URL: Key = Key::new("forward.url", Kind::String, scope::CONFIG | scope::DEVICE, None);

/// Additional HTTP header that can be used for authorization.
pub const FORWARD_HEADER: Key = Key::new("forward.header", Kind::String, scope::CONFIG, None);

/// Enable position forwarding retries.
pub const FORWARD_RETRY_ENABLE: Key = Key::new("forward.retry.enable", Kind::Bool, scope::CONFIG, None);

/// Position forwarding retry first delay in milliseconds.
pub const FORWARD_RETRY_DELAY: Key = Key::new("forward.retry.delay", Kind::Int, scope::CONFIG, Some("100"));

/// Position forwarding retry maximum retries.
pub const FORWARD_RETRY_COUNT: Key = Key::new("forward.retry.count", Kind::Int, scope::CONFIG, Some("10"));

/// Position forwarding retry pending positions limit.
pub const FORWARD_RETRY_LIMIT: Key = Key::new("forward.retry.limit", Kind::Int, scope::CONFIG, Some("100"));

/// Events forwarding format.
pub const EVENT_FORWARD_TYPE: Key = Key::new("event.forward.type", Kind::String, scope::CONFIG, Some("json"));

/// Events forwarding AMQP exchange.
pub const EVENT_FORWARD_EXCHANGE: Key =
    Key::new("event.forward.exchange", Kind::String, scope::CONFIG, Some("traccar"));

/// Events forwarding Kafka topic or AMQP routing key.
pub const EVENT_FORWARD_TOPIC: Key = Key::new("event.forward.topic", Kind::String, scope::CONFIG, Some("events"));

/// Events forwarding URL.
pub const EVENT_FORWARD_URL: Key = Key::new("event.forward.url", Kind::String, scope::CONFIG, None);

/// Events forwarding headers.
pub const EVENT_FORWARD_HEADERS: Key = Key::new("event.forward.header", Kind::String, scope::CONFIG, None);

/// Root folder for all template files.
pub const TEMPLATES_ROOT: Key = Key::new("templates.root", Kind::String, scope::CONFIG, Some("templates"));

/// Log emails instead of sending them via SMTP.
pub const MAIL_DEBUG: Key = Key::new("mail.debug", Kind::Bool, scope::CONFIG, None);

/// Restrict global SMTP configuration to system messages only (e.g.
pub const MAIL_SMTP_SYSTEM_ONLY: Key = Key::new("mail.smtp.systemOnly", Kind::Bool, scope::CONFIG, None);

/// Force SMTP settings from the config file and ignore user attributes.
pub const MAIL_SMTP_IGNORE_USER_CONFIG: Key = Key::new("mail.smtp.ignoreUserConfig", Kind::Bool, scope::CONFIG, None);

/// The SMTP server to connect to.
pub const MAIL_SMTP_HOST: Key = Key::new("mail.smtp.host", Kind::String, scope::CONFIG | scope::USER, None);

/// The SMTP server port to connect.
pub const MAIL_SMTP_PORT: Key = Key::new("mail.smtp.port", Kind::Int, scope::CONFIG | scope::USER, Some("25"));

/// Email transport protocol.
pub const MAIL_TRANSPORT_PROTOCOL: Key =
    Key::new("mail.transport.protocol", Kind::String, scope::CONFIG | scope::USER, Some("smtp"));

/// If true, enables the use of the STARTTLS command (if supported by the server) to switch the connection to a TLS-protected connection before issuing any login commands.
pub const MAIL_SMTP_STARTTLS_ENABLE: Key =
    Key::new("mail.smtp.starttls.enable", Kind::Bool, scope::CONFIG | scope::USER, None);

/// If true, requires the use of the STARTTLS command.
pub const MAIL_SMTP_STARTTLS_REQUIRED: Key =
    Key::new("mail.smtp.starttls.required", Kind::Bool, scope::CONFIG | scope::USER, None);

/// If set to true, use SSL to connect and use the SSL port by default.
pub const MAIL_SMTP_SSL_ENABLE: Key = Key::new("mail.smtp.ssl.enable", Kind::Bool, scope::CONFIG | scope::USER, None);

/// If set to "*", all hosts are trusted.
pub const MAIL_SMTP_SSL_TRUST: Key = Key::new("mail.smtp.ssl.trust", Kind::String, scope::CONFIG | scope::USER, None);

/// Specifies the SSL protocols that will be enabled for SSL connections.
pub const MAIL_SMTP_SSL_PROTOCOLS: Key =
    Key::new("mail.smtp.ssl.protocols", Kind::String, scope::CONFIG | scope::USER, None);

/// SMTP connection username.
pub const MAIL_SMTP_USERNAME: Key = Key::new("mail.smtp.username", Kind::String, scope::CONFIG | scope::USER, None);

/// SMTP connection password.
pub const MAIL_SMTP_PASSWORD: Key = Key::new("mail.smtp.password", Kind::String, scope::CONFIG | scope::USER, None);

/// Email address to use for SMTP MAIL command.
pub const MAIL_SMTP_FROM: Key = Key::new("mail.smtp.from", Kind::String, scope::CONFIG | scope::USER, None);

/// The personal name for the email from address.
pub const MAIL_SMTP_FROM_NAME: Key = Key::new("mail.smtp.fromName", Kind::String, scope::CONFIG | scope::USER, None);

/// SMTP connect, read and write timeout in milliseconds.
pub const MAIL_SMTP_TIMEOUT: Key = Key::new("mail.smtp.timeout", Kind::Int, scope::CONFIG, Some("5000"));

/// SMS API service full URL.
pub const SMS_HTTP_URL: Key = Key::new("sms.http.url", Kind::String, scope::CONFIG, None);

/// SMS API authorization header name.
pub const SMS_HTTP_AUTHORIZATION_HEADER: Key =
    Key::new("sms.http.authorizationHeader", Kind::String, scope::CONFIG, Some("Authorization"));

/// SMS API authorization header value.
pub const SMS_HTTP_AUTHORIZATION: Key = Key::new("sms.http.authorization", Kind::String, scope::CONFIG, None);

/// SMS API basic authentication user.
pub const SMS_HTTP_USER: Key = Key::new("sms.http.user", Kind::String, scope::CONFIG, None);

/// SMS API basic authentication password.
pub const SMS_HTTP_PASSWORD: Key = Key::new("sms.http.password", Kind::String, scope::CONFIG, None);

/// SMS API body template.
pub const SMS_HTTP_TEMPLATE: Key = Key::new("sms.http.template", Kind::String, scope::CONFIG, None);

/// AWS Access Key with SNS permission.
pub const SMS_AWS_ACCESS: Key = Key::new("sms.aws.access", Kind::String, scope::CONFIG, None);

/// AWS Secret Access Key with SNS permission.
pub const SMS_AWS_SECRET: Key = Key::new("sms.aws.secret", Kind::String, scope::CONFIG, None);

/// AWS Region for SNS service.
pub const SMS_AWS_REGION: Key = Key::new("sms.aws.region", Kind::String, scope::CONFIG, None);

/// Command sender type for the device.
pub const COMMAND_SENDER: Key = Key::new("command.sender", Kind::String, scope::DEVICE, None);

/// Firebase service account JSON for push commands.
pub const COMMAND_CLIENT_SERVICE_ACCOUNT: Key =
    Key::new("command.client.serviceAccount", Kind::String, scope::CONFIG, None);

/// Enable Google Find Hub command sender.
pub const COMMAND_FIND_HUB_ENABLE: Key = Key::new("command.findHub.enable", Kind::Bool, scope::CONFIG, Some("false"));

/// Google Find Hub service URL.
pub const COMMAND_FIND_HUB_URL: Key = Key::new("command.findHub.url", Kind::String, scope::DEVICE, None);

/// Google Find Hub service API key.
pub const COMMAND_FIND_HUB_KEY: Key = Key::new("command.findHub.key", Kind::String, scope::DEVICE, None);

/// Enabled notification options.
pub const NOTIFICATOR_TYPES: Key = Key::new("notificator.types", Kind::String, scope::CONFIG, Some("web,mail,command"));

/// If the event time is too old, we should not send notifications.
pub const NOTIFICATOR_TIME_THRESHOLD: Key =
    Key::new("notificator.timeThreshold", Kind::Long, scope::CONFIG, Some("900000"));

/// Traccar notification API key.
pub const NOTIFICATOR_TRACCAR_KEY: Key = Key::new("notificator.traccar.key", Kind::String, scope::CONFIG, None);

/// Firebase service account JSON for push notifications.
pub const NOTIFICATOR_FIREBASE_SERVICE_ACCOUNT: Key =
    Key::new("notificator.firebase.serviceAccount", Kind::String, scope::CONFIG, None);

/// Firebase message delivery mode.
pub const NOTIFICATOR_FIREBASE_MODE: Key =
    Key::new("notificator.firebase.mode", Kind::String, scope::CONFIG, Some("direct"));

/// Pushover notification user name.
pub const NOTIFICATOR_PUSHOVER_USER: Key = Key::new("notificator.pushover.user", Kind::String, scope::CONFIG, None);

/// Pushover notification user token.
pub const NOTIFICATOR_PUSHOVER_TOKEN: Key = Key::new("notificator.pushover.token", Kind::String, scope::CONFIG, None);

/// Telegram notification API key.
pub const NOTIFICATOR_TELEGRAM_KEY: Key = Key::new("notificator.telegram.key", Kind::String, scope::CONFIG, None);

/// Telegram notification chat id to post messages to.
pub const NOTIFICATOR_TELEGRAM_CHAT_ID: Key =
    Key::new("notificator.telegram.chatId", Kind::String, scope::CONFIG, None);

/// Telegram notification send location message.
pub const NOTIFICATOR_TELEGRAM_SEND_LOCATION: Key =
    Key::new("notificator.telegram.sendLocation", Kind::Bool, scope::CONFIG | scope::USER, None);

/// Telegram notification proxy URL.
pub const NOTIFICATOR_TELEGRAM_PROXY_URL: Key =
    Key::new("notificator.telegram.proxy.url", Kind::String, scope::CONFIG, None);

/// Telegram notification base URL.
pub const NOTIFICATOR_TELEGRAM_BASE_URL: Key =
    Key::new("notificator.telegram.base.url", Kind::String, scope::CONFIG, None);

/// WhatsApp Cloud API permanent access token.
pub const NOTIFICATOR_WHATSAPP_TOKEN: Key = Key::new("notificator.whatsapp.token", Kind::String, scope::CONFIG, None);

/// WhatsApp Cloud API phone number id.
pub const NOTIFICATOR_WHATSAPP_PHONE_NUMBER_ID: Key =
    Key::new("notificator.whatsapp.phoneNumberId", Kind::String, scope::CONFIG, None);

/// WhatsApp Cloud API template name.
pub const NOTIFICATOR_WHATSAPP_TEMPLATE_NAME: Key =
    Key::new("notificator.whatsapp.templateName", Kind::String, scope::CONFIG, None);

/// WhatsApp Cloud API template language code.
pub const NOTIFICATOR_WHATSAPP_TEMPLATE_LANGUAGE: Key =
    Key::new("notificator.whatsapp.templateLanguage", Kind::String, scope::CONFIG, Some("en_US"));

/// Enable user expiration email notification.
pub const NOTIFICATION_EXPIRATION_USER: Key = Key::new("notification.expiration.user", Kind::Bool, scope::CONFIG, None);

/// User expiration reminder.
pub const NOTIFICATION_EXPIRATION_USER_REMINDER: Key =
    Key::new("notification.expiration.user.reminder", Kind::Long, scope::CONFIG, None);

/// Enable device expiration email notification.
pub const NOTIFICATION_EXPIRATION_DEVICE: Key =
    Key::new("notification.expiration.device", Kind::Bool, scope::CONFIG, None);

/// Device expiration reminder.
pub const NOTIFICATION_EXPIRATION_DEVICE_REMINDER: Key =
    Key::new("notification.expiration.device.reminder", Kind::Long, scope::CONFIG, None);

/// Block notifications for specific users.
pub const NOTIFICATION_BLOCK_USERS: Key = Key::new("notification.block.users", Kind::String, scope::CONFIG, None);

/// Enable server-side Excel report generation for downloads and email attachments.
pub const REPORT_EXCEL_ENABLED: Key = Key::new("report.excel.enabled", Kind::Bool, scope::CONFIG, None);

/// Maximum time period for reports in seconds.
pub const REPORT_PERIOD_LIMIT: Key = Key::new("report.periodLimit", Kind::Long, scope::CONFIG, None);

/// Maximum number of positions returned by a single history or export request.
pub const REPORT_MAX_POSITIONS: Key = Key::new("report.maxPositions", Kind::Int, scope::CONFIG, Some("50000"));

/// Maximum number of rows in a trips or stops report for on-demand geocoding, across all devices.
pub const REPORT_GEOCODER_LIMIT: Key = Key::new("report.geocoderLimit", Kind::Int, scope::CONFIG, Some("50"));

/// Time threshold for fast reports.
pub const REPORT_FAST_THRESHOLD: Key = Key::new("report.fastThreshold", Kind::Long, scope::CONFIG, Some("86400"));

/// Enable new trips calculation logic.
pub const REPORT_TRIP_NEW_LOGIC: Key = Key::new("report.trip.newLogic", Kind::Bool, scope::CONFIG, Some("true"));

/// Distances above the minimum are considered trips.
pub const REPORT_TRIP_MIN_DISTANCE: Key =
    Key::new("report.trip.minDistance", Kind::Long, scope::CONFIG | scope::DEVICE, Some("200"));

/// If the device doesn't move for the minimum duration, it is considered a stop.
pub const REPORT_TRIP_MIN_DURATION: Key =
    Key::new("report.trip.minDuration", Kind::Long, scope::CONFIG | scope::DEVICE, Some("180"));

/// Gaps of more than specified time are treated as stop/trip/stop based on average speed.
pub const REPORT_TRIP_STOP_GAP: Key =
    Key::new("report.trip.stopGap", Kind::Long, scope::CONFIG | scope::DEVICE, Some("3600"));

/// Trips less than minimal duration and minimal distance are ignored.
pub const REPORT_TRIP_MINIMAL_TRIP_DISTANCE: Key =
    Key::new("report.trip.minimalTripDistance", Kind::Long, scope::CONFIG | scope::DEVICE, Some("500"));

/// Trips less than minimal duration and minimal distance are ignored.
pub const REPORT_TRIP_MINIMAL_TRIP_DURATION: Key =
    Key::new("report.trip.minimalTripDuration", Kind::Long, scope::CONFIG | scope::DEVICE, Some("300"));

/// Parking shorter than the minimum duration does not split a trip.
pub const REPORT_TRIP_MINIMAL_PARKING_DURATION: Key =
    Key::new("report.trip.minimalParkingDuration", Kind::Long, scope::CONFIG | scope::DEVICE, Some("300"));

/// Gaps of more than specified time are counted as stops.
pub const REPORT_TRIP_MINIMAL_NO_DATA_DURATION: Key =
    Key::new("report.trip.minimalNoDataDuration", Kind::Long, scope::CONFIG | scope::DEVICE, Some("3600"));

/// Flag to enable ignition use for trips calculation.
pub const REPORT_TRIP_USE_IGNITION: Key =
    Key::new("report.trip.useIgnition", Kind::Bool, scope::CONFIG | scope::DEVICE, Some("false"));

/// Ignore odometer value reported by the device and use server-calculated total distance instead.
pub const REPORT_IGNORE_ODOMETER: Key =
    Key::new("report.ignoreOdometer", Kind::Bool, scope::CONFIG | scope::DEVICE, Some("false"));

/// Boolean flag to enable or disable position filtering.
pub const FILTER_ENABLE: Key = Key::new("filter.enable", Kind::Bool, scope::CONFIG, Some("true"));

/// Filter positions outside the device calendar.
pub const FILTER_CALENDAR: Key = Key::new("filter.calendar", Kind::Bool, scope::CONFIG | scope::DEVICE, None);

/// Filter invalid (valid field is set to false) positions.
pub const FILTER_INVALID: Key = Key::new("filter.invalid", Kind::Bool, scope::CONFIG | scope::DEVICE, None);

/// Filter zero coordinates.
pub const FILTER_ZERO: Key = Key::new("filter.zero", Kind::Bool, scope::CONFIG | scope::DEVICE, None);

/// Filter duplicate records (duplicates are detected by time value).
pub const FILTER_DUPLICATE: Key = Key::new("filter.duplicate", Kind::Bool, scope::CONFIG | scope::DEVICE, None);

/// Filter messages that do not have GPS location.
pub const FILTER_OUTDATED: Key = Key::new("filter.outdated", Kind::Bool, scope::CONFIG | scope::DEVICE, None);

/// Filter records with fix or device time in the future.
pub const FILTER_FUTURE: Key = Key::new("filter.future", Kind::Long, scope::CONFIG | scope::DEVICE, Some("86400"));

/// Filter records with fix or device time in the past.
pub const FILTER_PAST: Key = Key::new("filter.past", Kind::Long, scope::CONFIG | scope::DEVICE, None);

/// Filter positions with accuracy less than specified value in meters.
pub const FILTER_ACCURACY: Key = Key::new("filter.accuracy", Kind::Int, scope::CONFIG | scope::DEVICE, None);

/// Filter cell and wifi locations that are coming from geolocation provider.
pub const FILTER_APPROXIMATE: Key = Key::new("filter.approximate", Kind::Bool, scope::CONFIG | scope::DEVICE, None);

/// Filter positions with exactly zero speed values.
pub const FILTER_STATIC: Key = Key::new("filter.static", Kind::Bool, scope::CONFIG | scope::DEVICE, None);

/// Filter records by distance.
pub const FILTER_DISTANCE: Key = Key::new("filter.distance", Kind::Int, scope::CONFIG | scope::DEVICE, None);

/// Filter records by Maximum Speed value in knots.
pub const FILTER_MAX_SPEED: Key = Key::new("filter.maxSpeed", Kind::Int, scope::CONFIG | scope::DEVICE, None);

/// Filter position if time from previous position is less than specified value in seconds.
pub const FILTER_MIN_PERIOD: Key = Key::new("filter.minPeriod", Kind::Int, scope::CONFIG | scope::DEVICE, None);

/// Throttle positions if the daily limit is exceeded for the device.
pub const FILTER_DAILY_LIMIT: Key = Key::new("filter.dailyLimit", Kind::Int, scope::CONFIG | scope::DEVICE, None);

/// Throttle positions if the daily stored position limit is reached across all devices on this server.
pub const FILTER_GLOBAL_DAILY_LIMIT: Key = Key::new("filter.globalDailyLimit", Kind::Int, scope::CONFIG, None);

/// Throttling interval if the device or global daily limit is exceeded.
pub const FILTER_DAILY_LIMIT_INTERVAL: Key =
    Key::new("filter.dailyLimitInterval", Kind::Int, scope::CONFIG | scope::DEVICE, None);

/// Time limit for filtering in seconds.
pub const FILTER_SKIP_LIMIT: Key = Key::new("filter.skipLimit", Kind::Long, scope::CONFIG | scope::DEVICE, None);

/// List of attributes that prevent filtering.
pub const FILTER_SKIP_ATTRIBUTES: Key =
    Key::new("filter.skipAttributes", Kind::String, scope::CONFIG | scope::DEVICE, Some(""));

/// Override device time.
pub const TIME_OVERRIDE: Key = Key::new("time.override", Kind::String, scope::CONFIG | scope::DEVICE, None);

/// List of protocols to enable.
pub const PROTOCOLS_ENABLE: Key = Key::new("protocols.enable", Kind::String, scope::CONFIG, None);

/// Default transport when initializing protocol settings in the database: TCP, UDP, ALL, or DISABLED.
pub const PROTOCOLS_DEFAULT_TRANSPORT: Key =
    Key::new("protocols.defaultTransport", Kind::String, scope::CONFIG, Some("ALL"));

/// List of protocols for overriding time.
pub const TIME_PROTOCOLS: Key = Key::new("time.protocols", Kind::String, scope::CONFIG, None);

/// Replaces coordinates with the last known coordinates if the change is less than 'coordinates.minError' meters or more than 'coordinates.maxError' meters.
pub const COORDINATES_FILTER: Key = Key::new("coordinates.filter", Kind::Bool, scope::CONFIG, None);

/// Replace coordinates of invalid (valid field is set to false) positions with the last known coordinates.
pub const COORDINATES_FILTER_INVALID: Key =
    Key::new("coordinates.filterInvalid", Kind::Bool, scope::CONFIG, Some("false"));

/// Distance in meters.
pub const COORDINATES_MIN_ERROR: Key = Key::new("coordinates.minError", Kind::Int, scope::CONFIG, None);

/// Distance in meters.
pub const COORDINATES_MAX_ERROR: Key = Key::new("coordinates.maxError", Kind::Int, scope::CONFIG, None);

/// Enable saving device IP address information.
pub const PROCESSING_REMOTE_ADDRESS_ENABLE: Key =
    Key::new("processing.remoteAddress.enable", Kind::Bool, scope::CONFIG, None);

/// Use linked driver id for positions if a device does not send driver id.
pub const PROCESSING_USE_LINKED_DRIVER: Key = Key::new("processing.useLinkedDriver", Kind::Bool, scope::CONFIG, None);

/// Enable copying of missing attributes from last position to the current one.
pub const PROCESSING_COPY_ATTRIBUTES_ENABLE: Key =
    Key::new("processing.copyAttributes.enable", Kind::Bool, scope::CONFIG, None);

/// List of attributes to copy.
pub const PROCESSING_COPY_ATTRIBUTES: Key =
    Key::new("processing.copyAttributes", Kind::String, scope::CONFIG | scope::DEVICE, None);

/// Include device attributes in the computed attribute context.
pub const PROCESSING_COMPUTED_ATTRIBUTES_DEVICE_ATTRIBUTES: Key =
    Key::new("processing.computedAttributes.deviceAttributes", Kind::Bool, scope::CONFIG, None);

/// Include last position attributes in the computed attribute context.
pub const PROCESSING_COMPUTED_ATTRIBUTES_LAST_ATTRIBUTES: Key =
    Key::new("processing.computedAttributes.lastAttributes", Kind::Bool, scope::CONFIG, None);

/// Maximum number of parsed computed attribute expressions to cache.
pub const PROCESSING_COMPUTED_ATTRIBUTES_CACHE_SIZE: Key =
    Key::new("processing.computedAttributes.cacheSize", Kind::Int, scope::CONFIG, Some("128"));

/// Cache computed attribute expressions shorter than this number of characters.
pub const PROCESSING_COMPUTED_ATTRIBUTES_CACHE_THRESHOLD: Key =
    Key::new("processing.computedAttributes.cacheThreshold", Kind::Int, scope::CONFIG, Some("1024"));

/// Enable local variables declaration.
pub const PROCESSING_COMPUTED_ATTRIBUTES_LOCAL_VARIABLES: Key =
    Key::new("processing.computedAttributes.localVariables", Kind::Bool, scope::CONFIG, None);

/// Enable loop processing.
pub const PROCESSING_COMPUTED_ATTRIBUTES_LOOPS: Key =
    Key::new("processing.computedAttributes.loops", Kind::Bool, scope::CONFIG, None);

/// Enable new instance creation.
pub const PROCESSING_COMPUTED_ATTRIBUTES_NEW_INSTANCE_CREATION: Key =
    Key::new("processing.computedAttributes.newInstanceCreation", Kind::Bool, scope::CONFIG, None);

/// Boolean flag to enable or disable reverse geocoder.
pub const GEOCODER_ENABLE: Key = Key::new("geocoder.enable", Kind::Bool, scope::CONFIG, Some("true"));

/// Reverse geocoder type.
pub const GEOCODER_TYPE: Key = Key::new("geocoder.type", Kind::String, scope::CONFIG, Some("locationiq"));

/// Geocoder server URL.
pub const GEOCODER_URL: Key = Key::new("geocoder.url", Kind::String, scope::CONFIG, None);

/// Provider API key.
pub const GEOCODER_KEY: Key = Key::new("geocoder.key", Kind::String, scope::CONFIG, None);

/// Language parameter for providers that support localization (e.g.
pub const GEOCODER_LANGUAGE: Key = Key::new("geocoder.language", Kind::String, scope::CONFIG, None);

/// Address format string.
pub const GEOCODER_FORMAT: Key = Key::new("geocoder.format", Kind::String, scope::CONFIG, None);

/// Cache size for geocoding results.
pub const GEOCODER_CACHE_SIZE: Key = Key::new("geocoder.cacheSize", Kind::Int, scope::CONFIG, None);

/// Disable automatic reverse geocoding requests for all positions.
pub const GEOCODER_IGNORE_POSITIONS: Key =
    Key::new("geocoder.ignorePositions", Kind::Bool, scope::CONFIG, Some("true"));

/// Optional parameter to specify minimum distance for new reverse geocoding request.
pub const GEOCODER_REUSE_DISTANCE: Key = Key::new("geocoder.reuseDistance", Kind::Int, scope::CONFIG, None);

/// Perform geocoding when preparing reports and sending notifications.
pub const GEOCODER_ON_REQUEST: Key = Key::new("geocoder.onRequest", Kind::Bool, scope::CONFIG, Some("true"));

/// Boolean flag to enable map matcher.
pub const MAP_MATCHER_ENABLE: Key = Key::new("mapMatcher.enable", Kind::Bool, scope::CONFIG, None);

/// Map matcher provider type.
pub const MAP_MATCHER_TYPE: Key = Key::new("mapMatcher.type", Kind::String, scope::CONFIG, Some("traccar"));

/// Map matcher service URL.
pub const MAP_MATCHER_URL: Key = Key::new("mapMatcher.url", Kind::String, scope::CONFIG, None);

/// Map matcher provider API key.
pub const MAP_MATCHER_KEY: Key = Key::new("mapMatcher.key", Kind::String, scope::CONFIG, None);

/// Boolean flag to enable LBS location resolution.
pub const GEOLOCATION_ENABLE: Key = Key::new("geolocation.enable", Kind::Bool, scope::CONFIG, None);

/// Provider to use for LBS location.
pub const GEOLOCATION_TYPE: Key = Key::new("geolocation.type", Kind::String, scope::CONFIG, None);

/// Geolocation provider API URL address.
pub const GEOLOCATION_URL: Key = Key::new("geolocation.url", Kind::String, scope::CONFIG, None);

/// Provider API key.
pub const GEOLOCATION_KEY: Key = Key::new("geolocation.key", Kind::String, scope::CONFIG, None);

/// Boolean flag to apply geolocation to invalid positions.
pub const GEOLOCATION_PROCESS_INVALID_POSITIONS: Key =
    Key::new("geolocation.processInvalidPositions", Kind::Bool, scope::CONFIG, None);

/// Reuse last geolocation result if network details have not changed.
pub const GEOLOCATION_REUSE: Key = Key::new("geolocation.reuse", Kind::Bool, scope::CONFIG, None);

/// Process geolocation only when Wi-Fi information is available.
pub const GEOLOCATION_REQUIRE_WIFI: Key = Key::new("geolocation.requireWifi", Kind::Bool, scope::CONFIG, None);

/// Default MCC value to use if device doesn't report MCC.
pub const GEOLOCATION_MCC: Key = Key::new("geolocation.mcc", Kind::Int, scope::CONFIG, None);

/// Default MNC value to use if device doesn't report MNC.
pub const GEOLOCATION_MNC: Key = Key::new("geolocation.mnc", Kind::Int, scope::CONFIG, None);

/// Boolean flag to enable speed limit API to get speed limit values depending on location.
pub const SPEED_LIMIT_ENABLE: Key = Key::new("speedLimit.enable", Kind::Bool, scope::CONFIG, None);

/// Provider to use for speed limit.
pub const SPEED_LIMIT_TYPE: Key = Key::new("speedLimit.type", Kind::String, scope::CONFIG, None);

/// Speed limit provider API URL address.
pub const SPEED_LIMIT_URL: Key = Key::new("speedLimit.url", Kind::String, scope::CONFIG, None);

/// Search radius for speed limit.
pub const SPEED_LIMIT_ACCURACY: Key = Key::new("speedLimit.accuracy", Kind::Int, scope::CONFIG, Some("100"));

/// Override latitude sign / hemisphere.
pub const LOCATION_LATITUDE_HEMISPHERE: Key =
    Key::new("location.latitudeHemisphere", Kind::String, scope::CONFIG, None);

/// Override longitude sign / hemisphere.
pub const LOCATION_LONGITUDE_HEMISPHERE: Key =
    Key::new("location.longitudeHemisphere", Kind::String, scope::CONFIG, None);

/// Jetty request log path.
pub const WEB_REQUEST_LOG_PATH: Key = Key::new("web.requestLog.path", Kind::String, scope::CONFIG, None);

/// Set the number of days before rotated request log files are deleted.
pub const WEB_REQUEST_LOG_RETAIN_DAYS: Key = Key::new("web.requestLog.retainDays", Kind::Int, scope::CONFIG, None);

/// Disable systemd health checks.
pub const WEB_DISABLE_HEALTH_CHECK: Key = Key::new("web.disableHealthCheck", Kind::Bool, scope::CONFIG, None);

/// If this parameter is set, Traccar will monitor drops in the number of stored messages.
pub const WEB_HEALTH_CHECK_DROP_THRESHOLD: Key =
    Key::new("web.healthCheck.dropThreshold", Kind::Double, scope::CONFIG, None);

/// Sets SameSite cookie attribute value.
pub const WEB_SAME_SITE_COOKIE: Key = Key::new("web.sameSiteCookie", Kind::String, scope::CONFIG, None);

/// Enables persisting Jetty sessions to the database.
pub const WEB_PERSIST_SESSION: Key = Key::new("web.persistSession", Kind::Bool, scope::CONFIG, None);

/// Public URL for the web app.
pub const WEB_URL: Key = Key::new("web.url", Kind::String, scope::CONFIG, None);

/// Show logs from unknown devices.
pub const WEB_SHOW_UNKNOWN_DEVICES: Key = Key::new("web.showUnknownDevices", Kind::Bool, scope::CONFIG, None);

/// Enable commands for a shared device.
pub const WEB_SHARE_DEVICE_COMMANDS: Key = Key::new("web.shareDevice.commands", Kind::Bool, scope::CONFIG, None);

/// Enable reports for a shared device.
pub const WEB_SHARE_DEVICE_REPORTS: Key = Key::new("web.shareDevice.reports", Kind::Bool, scope::CONFIG, None);

/// Enable MCP service.
pub const WEB_MCP_ENABLE: Key = Key::new("web.mcp.enable", Kind::Bool, scope::CONFIG, None);

/// Output logging to the standard terminal output instead of a log file.
pub const LOGGER_CONSOLE: Key = Key::new("logger.console", Kind::Bool, scope::CONFIG, None);

/// Log executed SQL queries.
pub const LOGGER_QUERIES: Key = Key::new("logger.queries", Kind::Bool, scope::CONFIG, None);

/// Log file name.
pub const LOGGER_FILE: Key = Key::new("logger.file", Kind::String, scope::CONFIG, Some("./logs/tracker-server.log"));

/// Logging level.
pub const LOGGER_LEVEL: Key = Key::new("logger.level", Kind::String, scope::CONFIG, Some("info"));

/// Print full exception traces.
pub const LOGGER_FULL_STACK_TRACES: Key = Key::new("logger.fullStackTraces", Kind::Bool, scope::CONFIG, None);

/// Create a new log file daily.
pub const LOGGER_ROTATE: Key = Key::new("logger.rotate", Kind::Bool, scope::CONFIG, Some("true"));

/// If all bytes are printable characters, log network data as text instead of HEX.
pub const LOGGER_TEXT_PROTOCOL: Key = Key::new("logger.decodeTextData", Kind::Bool, scope::CONFIG, Some("true"));

/// Log file rotation interval.
pub const LOGGER_ROTATE_INTERVAL: Key = Key::new("logger.rotate.interval", Kind::String, scope::CONFIG, Some("day"));

/// A list of position attributes to log.
pub const LOGGER_ATTRIBUTES: Key =
    Key::new("logger.attributes", Kind::String, scope::CONFIG, Some("time,position,speed,course,accuracy,result"));

/// Broadcast method.
pub const BROADCAST_TYPE: Key = Key::new("broadcast.type", Kind::String, scope::CONFIG, None);

/// Multicast interface.
pub const BROADCAST_INTERFACE: Key = Key::new("broadcast.interface", Kind::String, scope::CONFIG, None);

/// Multicast address or Redis URL for broadcasting synchronization events.
pub const BROADCAST_ADDRESS: Key = Key::new("broadcast.address", Kind::String, scope::CONFIG, None);

/// Multicast port for broadcasting synchronization events.
pub const BROADCAST_PORT: Key = Key::new("broadcast.port", Kind::Int, scope::CONFIG, None);

/// Flag to mark secondary servers.
pub const BROADCAST_SECONDARY: Key = Key::new("broadcast.secondary", Kind::Bool, scope::CONFIG, None);

/// Default port of every protocol.
pub const PROTOCOL_PORTS: &[(&str, u16)] = &[
    ("orbcomm", 0),
    ("gps103", 5001),
    ("tk103", 5002),
    ("gl100", 5003),
    ("gl200", 5004),
    ("t55", 5005),
    ("xexun", 5006),
    ("totem", 5007),
    ("enfora", 5008),
    ("meiligao", 5009),
    ("trv", 5010),
    ("suntech", 5011),
    ("progress", 5012),
    ("h02", 5013),
    ("jt600", 5014),
    ("jt808", 5015),
    ("v680", 5016),
    ("pt502", 5017),
    ("tr20", 5018),
    ("navis", 5019),
    ("meitrack", 5020),
    ("skypatrol", 5021),
    ("gt02", 5022),
    ("gt06", 5023),
    ("megastek", 5024),
    ("navigil", 5025),
    ("gpsgate", 5026),
    ("teltonika", 5027),
    ("mta6", 5028),
    ("tzone", 5029),
    ("tlt2h", 5030),
    ("taip", 5031),
    ("wondex", 5032),
    ("cellocator", 5033),
    ("galileo", 5034),
    ("ywt", 5035),
    ("tk102", 5036),
    ("intellitrac", 5037),
    ("gpsmta", 5038),
    ("wialon", 5039),
    ("carscop", 5040),
    ("apel", 5041),
    ("manpower", 5042),
    ("globalsat", 5043),
    ("atrack", 5044),
    ("pt3000", 5045),
    ("ruptela", 5046),
    ("topflytech", 5047),
    ("laipac", 5048),
    ("aplicom", 5049),
    ("gotop", 5050),
    ("sanav", 5051),
    ("gator", 5052),
    ("noran", 5053),
    ("m2m", 5054),
    ("osmand", 5055),
    ("easytrack", 5056),
    ("gpsmarker", 5057),
    ("khd", 5058),
    ("piligrim", 5059),
    ("stl060", 5060),
    ("cartrack", 5061),
    ("minifinder", 5062),
    ("haicom", 5063),
    ("eelink", 5064),
    ("box", 5065),
    ("freedom", 5066),
    ("telic", 5067),
    ("trackbox", 5068),
    ("visiontek", 5069),
    ("orion", 5070),
    ("riti", 5071),
    ("ulbotech", 5072),
    ("tramigo", 5073),
    ("tr900", 5074),
    ("ardi01", 5075),
    ("xt013", 5076),
    ("autofon", 5077),
    ("gosafe", 5078),
    ("tt8850", 5079),
    ("bce", 5080),
    ("xirgo", 5081),
    ("calamp", 5082),
    ("mtx", 5083),
    ("tytan", 5084),
    ("avl301", 5085),
    ("castel", 5086),
    ("mxt", 5087),
    ("cityeasy", 5088),
    ("aquila", 5089),
    ("flextrack", 5090),
    ("blackkite", 5091),
    ("adm", 5092),
    ("watch", 5093),
    ("t800x", 5094),
    ("upro", 5095),
    ("auro", 5096),
    ("disha", 5097),
    ("thinkrace", 5098),
    ("pathaway", 5099),
    ("arnavi", 5100),
    ("nvs", 5101),
    ("kenji", 5102),
    ("astra", 5103),
    ("homtecs", 5104),
    ("fox", 5105),
    ("gnx", 5106),
    ("arknav", 5107),
    ("supermate", 5108),
    ("appello", 5109),
    ("idpl", 5110),
    ("huasheng", 5111),
    ("l100", 5112),
    ("granit", 5113),
    ("carcell", 5114),
    ("obddongle", 5115),
    ("hunterpro", 5116),
    ("raveon", 5117),
    ("cradlepoint", 5118),
    ("arknavx8", 5119),
    ("autograde", 5120),
    ("oigo", 5121),
    ("jpkorjar", 5122),
    ("cguard", 5123),
    ("fifotrack", 5124),
    ("smokey", 5125),
    ("extremtrac", 5126),
    ("trakmate", 5127),
    ("at2000", 5128),
    ("maestro", 5129),
    ("ais", 5130),
    ("gt30", 5131),
    ("tmg", 5132),
    ("pretrace", 5133),
    ("pricol", 5134),
    ("siwi", 5135),
    ("starlink", 5136),
    ("dmt", 5137),
    ("xt2400", 5138),
    ("dmthttp", 5139),
    ("alematics", 5140),
    ("gps056", 5141),
    ("flexcomm", 5142),
    ("vt200", 5143),
    ("owntracks", 5144),
    ("vtfms", 5145),
    ("tlv", 5146),
    ("esky", 5147),
    ("genx", 5148),
    ("flespi", 5149),
    ("dway", 5150),
    ("recoda", 5151),
    ("oko", 5152),
    ("ivt401", 5153),
    ("sigfox", 5154),
    ("t57", 5155),
    ("spot", 5156),
    ("m2c", 5157),
    ("austinnb", 5158),
    ("opengts", 5159),
    ("cautela", 5160),
    ("continental", 5161),
    ("egts", 5162),
    ("robotrack", 5163),
    ("pt60", 5164),
    ("telemax", 5165),
    ("sabertek", 5166),
    ("retranslator", 5167),
    ("svias", 5168),
    ("eseal", 5169),
    ("freematics", 5170),
    ("avema", 5171),
    ("autotrack", 5172),
    ("tek", 5173),
    ("wristband", 5174),
    ("milesmate", 5176),
    ("anytrek", 5177),
    ("smartsole", 5178),
    ("its", 5179),
    ("xrb28", 5180),
    ("c2stek", 5181),
    ("nyitech", 5182),
    ("neos", 5183),
    ("satsol", 5184),
    ("globalstar", 5185),
    ("sanul", 5186),
    ("minifinder2", 5187),
    ("radar", 5188),
    ("techtlt", 5189),
    ("starcom", 5190),
    ("mictrack", 5191),
    ("plugin", 5192),
    ("leafspy", 5193),
    ("naviset", 5194),
    ("racedynamics", 5195),
    ("rst", 5196),
    ("pt215", 5197),
    ("pacifictrack", 5198),
    ("topin", 5199),
    ("outsafe", 5200),
    ("solarpowered", 5201),
    ("motor", 5202),
    ("omnicomm", 5203),
    ("s168", 5204),
    ("vnet", 5205),
    ("blue", 5206),
    ("pst", 5207),
    ("dingtek", 5208),
    ("wli", 5209),
    ("niot", 5210),
    ("portman", 5211),
    ("moovbox", 5212),
    ("futureway", 5213),
    ("polte", 5214),
    ("net", 5215),
    ("mobilogix", 5216),
    ("swiftech", 5217),
    ("iotm", 5218),
    ("dolphin", 5219),
    ("ennfu", 5220),
    ("maxpb", 5221),
    ("startek", 5222),
    ("gs100", 5223),
    ("mavlink2", 5224),
    ("uux", 5225),
    ("r12w", 5226),
    ("flexiblereport", 5227),
    ("thinkpower", 5228),
    ("stb", 5229),
    ("b2316", 5230),
    ("hoopo", 5231),
    ("dualcam", 5232),
    ("xexun2", 5233),
    ("techtocruz", 5234),
    ("flexapi", 5235),
    ("dsf22", 5236),
    ("jido", 5237),
    ("armoli", 5238),
    ("teratrack", 5239),
    ("envotech", 5240),
    ("bstpl", 5241),
    ("thuraya", 5242),
    ("ndtpv6", 5243),
    ("g1rus", 5244),
    ("rftrack", 5245),
    ("vlt", 5246),
    ("transync", 5247),
    ("t622iridium", 5248),
    ("pui", 5249),
    ("nto", 5250),
    ("ramac", 5251),
    ("positrex", 5252),
    ("dragino", 5253),
    ("fleetguide", 5254),
    ("valtrack", 5255),
    ("snapper", 5256),
    ("gl601", 5257),
    ("hyn600", 5258),
    ("jmak", 5259),
    ("bws", 5260),
    ("ttnhttp", 5261),
    ("smartcar", 5262),
    ("jt1078", 5263),
    ("xexun3", 5264),
    ("radshid", 5265),
    ("r16h", 5266),
    ("jimiphoto", 5267),
    ("teltonikairidium", 5268),
    ("accent", 5269),
];
