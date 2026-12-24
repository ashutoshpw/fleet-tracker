// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2019 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import {
  booleanKey, booleanSuffix, doubleKey, integerKey, integerSuffix, longKey, longSuffix, stringKey, stringSuffix,
} from './key';

/** Every configuration key of Traccar, with its default. */
export const Keys = {
  /** Network interface for the protocol. */
  PROTOCOL_ADDRESS: stringSuffix('.address', ['CONFIG']),
  /** Port number for the protocol. */
  PROTOCOL_PORT: integerSuffix('.port', ['CONFIG']),
  /** List of devices for polling protocols. */
  PROTOCOL_DEVICES: stringSuffix('.devices', ['CONFIG']),
  /** Polling interval in seconds. */
  PROTOCOL_INTERVAL: longSuffix('.interval', ['CONFIG']),
  /** Enable SSL support for the protocol. */
  PROTOCOL_SSL: booleanSuffix('.ssl', ['CONFIG']),
  /** Connection timeout value in seconds. */
  PROTOCOL_TIMEOUT: integerSuffix('.timeout', ['CONFIG']),
  /** Device password. */
  DEVICE_PASSWORD: stringKey('devicePassword', ['DEVICE']),
  /** Device password. */
  PROTOCOL_DEVICE_PASSWORD: stringSuffix('.devicePassword', ['CONFIG']),
  /** Default protocol mask to use. */
  PROTOCOL_MASK: integerSuffix('.mask', ['CONFIG']),
  /** Custom message length. */
  PROTOCOL_MESSAGE_LENGTH: integerSuffix('.messageLength', ['CONFIG']),
  /** Enable extended functionality for the protocol. */
  PROTOCOL_EXTENDED: booleanSuffix('.extended', ['CONFIG']),
  /** Decode string as UTF8 instead of ASCII. */
  PROTOCOL_UTF8: booleanSuffix('.utf8', ['CONFIG']),
  /** Enable CAN decoding for the protocol. */
  PROTOCOL_CAN: booleanSuffix('.can', ['CONFIG']),
  /** Indicates whether server acknowledgment is required. */
  PROTOCOL_ACK: booleanSuffix('.ack', ['CONFIG', 'DEVICE'], false),
  /** Ignore device-reported fix time. */
  PROTOCOL_IGNORE_FIX_TIME: booleanSuffix('.ignoreFixTime', ['CONFIG']),
  /** Decode additional TK103 attributes. */
  PROTOCOL_DECODE_LOW: booleanSuffix('.decodeLow', ['CONFIG']),
  /** Use long date format for Atrack protocol. */
  PROTOCOL_LONG_DATE: booleanSuffix('.longDate', ['CONFIG']),
  /** Use decimal fuel value format for Atrack protocol. */
  PROTOCOL_DECIMAL_FUEL: booleanSuffix('.decimalFuel', ['CONFIG']),
  /** Indicates additional custom attributes for Atrack protocol. */
  PROTOCOL_CUSTOM: booleanSuffix('.custom', ['CONFIG']),
  /** Custom format string for Atrack protocol. */
  PROTOCOL_FORM: stringSuffix('.form', ['CONFIG']),
  /** Frame mask for Atrack protocol. */
  PROTOCOL_FRAME_MASK: integerSuffix('.frameMask', ['CONFIG']),
  /** Protocol configuration. */
  PROTOCOL_CONFIG: stringSuffix('.config', ['CONFIG']),
  /** Alarm mapping for Atrack protocol. */
  PROTOCOL_ALARM_MAP: stringSuffix('.alarmMap', ['CONFIG']),
  /** Indicates whether TAIP protocol should have prefixes for messages. */
  PROTOCOL_PREFIX: booleanSuffix('.prefix', ['CONFIG']),
  /** Some devices require server address confirmation. */
  PROTOCOL_SERVER: stringSuffix('.server', ['CONFIG']),
  /** Speed units for the protocol. */
  PROTOCOL_SPEED: stringSuffix('.speed', ['CONFIG']),
  /** Custom format string 0 for GlobalSat protocol. */
  PROTOCOL_FORMAT_0: stringSuffix('.format0', ['CONFIG'], 'TSPRXAB27GHKLMnaicz*U!'),
  /** Custom format string 1 for GlobalSat protocol. */
  PROTOCOL_FORMAT_1: stringSuffix('.format1', ['CONFIG'], 'SARY*U!'),
  /** Custom report columns for Genx protocol. */
  PROTOCOL_REPORT_COLUMNS: stringSuffix('.reportColumns', ['CONFIG'], '1,2,3,4'),
  /** Protocol type for Suntech. */
  PROTOCOL_TYPE: integerKey('suntech.protocolType', ['CONFIG', 'DEVICE']),
  /** Suntech HBM configuration value. */
  PROTOCOL_HBM: integerKey('suntech.hbm', ['CONFIG', 'DEVICE']),
  /** Format includes ADC value. */
  PROTOCOL_INCLUDE_ADC: booleanSuffix('.includeAdc', ['CONFIG', 'DEVICE']),
  /** Format includes RPM value. */
  PROTOCOL_INCLUDE_RPM: booleanSuffix('.includeRpm', ['CONFIG', 'DEVICE']),
  /** Format includes temperature values. */
  PROTOCOL_INCLUDE_TEMPERATURE: booleanSuffix('.includeTemp', ['CONFIG', 'DEVICE']),
  /** Disable commands for the protocol. */
  PROTOCOL_DISABLE_COMMANDS: booleanSuffix('.disableCommands', ['CONFIG']),
  /** Protocol format. */
  PROTOCOL_FORMAT: stringSuffix('.format', ['CONFIG', 'DEVICE']),
  /** Protocol date format. */
  PROTOCOL_DATE_FORMAT: stringSuffix('.dateFormat', ['DEVICE']),
  /** Device time zone. */
  DECODER_TIMEZONE: stringKey('decoder.timezone', ['CONFIG', 'DEVICE']),
  /** ORBCOMM API access id. */
  ORBCOMM_ACCESS_ID: stringKey('orbcomm.accessId', ['CONFIG']),
  /** ORBCOMM API password. */
  ORBCOMM_PASSWORD: stringKey('orbcomm.password', ['CONFIG']),
  /** Smartcar management token used for webhook verification. */
  SMARTCAR_MANAGEMENT_TOKEN: stringKey('smartcar.managementToken', ['CONFIG']),
  /** Minimum accuracy to include. */
  OSMAND_MIN_ACCURACY: doubleKey('osmand.minAccuracy', ['CONFIG'], 10),
  /** Use alternative format for the protocol of commands. */
  PROTOCOL_ALTERNATIVE: booleanSuffix('.alternative', ['CONFIG', 'DEVICE'], false),
  /** Protocol format includes a language field. */
  PROTOCOL_LANGUAGE: booleanSuffix('.language', ['CONFIG', 'DEVICE'], false),
  /** If not zero, enable buffering of incoming data to handle ordering locations. */
  SERVER_BUFFERING_THRESHOLD: longKey('server.buffering.threshold', ['CONFIG'], 3000),
  /** Server wide connection timeout value in seconds. */
  SERVER_TIMEOUT: integerKey('server.timeout', ['CONFIG'], 1800),
  /** Send device responses immediately before writing it in the database. */
  SERVER_DELAY_ACKNOWLEDGEMENT: booleanKey('server.delayAcknowledgement', ['CONFIG']),
  /** Number of Netty boss threads. */
  SERVER_NETTY_BOSS_THREADS: integerKey('server.nettyBossThreads', ['CONFIG'], 0),
  /** Number of Netty worker threads. */
  SERVER_NETTY_WORKER_THREADS: integerKey('server.nettyThreads', ['CONFIG'], 0),
  /** Address for uploading aggregated anonymous usage statistics. */
  SERVER_STATISTICS: stringKey('server.statistics', ['CONFIG'], 'https://www.traccar.org/analytics/'),
  /** Fuel drop threshold value. */
  EVENT_FUEL_DROP_THRESHOLD: doubleKey('fuelDropThreshold', ['SERVER', 'DEVICE'], 0),
  /** Fuel increase threshold value. */
  EVENT_FUEL_INCREASE_THRESHOLD: doubleKey('fuelIncreaseThreshold', ['SERVER', 'DEVICE'], 0),
  /** Device fuel tank capacity in liters. */
  FUEL_CAPACITY: stringKey('fuelCapacity', ['DEVICE']),
  /** Speed limit value in knots. */
  EVENT_OVERSPEED_LIMIT: doubleKey('speedLimit', ['SERVER', 'DEVICE'], 0),
  /** Distance in meters at which a linked device entering this range triggers a proximity enter event. */
  EVENT_PROXIMITY_ENTER_DISTANCE: doubleKey('proximityEnterDistance', ['DEVICE'], 0),
  /** Distance in meters at which a linked device leaving this range triggers a proximity exit event. */
  EVENT_PROXIMITY_EXIT_DISTANCE: doubleKey('proximityExitDistance', ['DEVICE'], 0),
  /** Distance in meters that defines "near" for the unaccompanied motion event. */
  EVENT_UNACCOMPANIED_DISTANCE: doubleKey('unaccompaniedDistance', ['DEVICE'], 0),
  /** Disable device sharing on the server. */
  DEVICE_SHARE_DISABLE: booleanKey('disableShare', ['SERVER']),
  /** Speed limit threshold multiplier. */
  EVENT_OVERSPEED_THRESHOLD_MULTIPLIER: doubleKey('event.overspeed.thresholdMultiplier', ['CONFIG'], 1),
  /** Minimal overspeed duration to trigger the event. */
  EVENT_OVERSPEED_MINIMAL_DURATION: longKey('event.overspeed.minimalDuration', ['CONFIG']),
  /** Relevant only for geofence speed limits. */
  EVENT_OVERSPEED_PREFER_LOWEST: booleanKey('event.overspeed.preferLowest', ['CONFIG']),
  /**
   * Check the straight line segment between consecutive positions for geofence boundary crossings, so a visit is
   * detected even if no position was received inside the geofence (e.g.
   */
  EVENT_GEOFENCE_SEGMENT_CROSSING: booleanKey('event.geofence.segmentCrossing', ['CONFIG'], false),
  /** Driver behavior acceleration threshold. */
  EVENT_BEHAVIOR_ACCELERATION_THRESHOLD: doubleKey('event.behavior.accelerationThreshold', ['CONFIG']),
  /** Driver behavior braking threshold. */
  EVENT_BEHAVIOR_BRAKING_THRESHOLD: doubleKey('event.behavior.brakingThreshold', ['CONFIG']),
  /** Do not generate an alert event if the same alert was present in the last known location. */
  EVENT_IGNORE_DUPLICATE_ALERTS: booleanKey('event.ignoreDuplicateAlerts', ['CONFIG'], true),
  /** Generate device connection status events (deviceOnline, deviceOffline, deviceUnknown) on status changes. */
  EVENT_STATUS_ENABLE: booleanKey('event.status.enable', ['CONFIG', 'DEVICE'], false),
  /** If the speed is above specified value, the object is considered to be in motion. */
  EVENT_MOTION_SPEED_THRESHOLD: doubleKey('event.motion.speedThreshold', ['CONFIG', 'DEVICE'], 0.01),
  /** Enable in-memory database instead of an SQL database. */
  DATABASE_MEMORY: booleanKey('database.memory', ['CONFIG']),
  /** Path to the database driver JAR file. */
  DATABASE_DRIVER_FILE: stringKey('database.driverFile', ['CONFIG']),
  /** Database driver Java class. */
  DATABASE_DRIVER: stringKey('database.driver', ['CONFIG']),
  /** Database connection URL. */
  DATABASE_URL: stringKey('database.url', ['CONFIG']),
  /** Database user name. */
  DATABASE_USER: stringKey('database.user', ['CONFIG']),
  /** Database user password. */
  DATABASE_PASSWORD: stringKey('database.password', ['CONFIG']),
  /** Path to Liquibase master changelog file. */
  DATABASE_CHANGELOG: stringKey('database.changelog', ['CONFIG'], './schema/changelog-master.xml'),
  /** Database connection pool size. */
  DATABASE_MAX_POOL_SIZE: integerKey('database.maxPoolSize', ['CONFIG'], 20),
  /** Number of rows fetched per round trip for streamed queries (position history and exports). */
  DATABASE_STREAM_FETCH_SIZE: integerKey('database.streamFetchSize', ['CONFIG'], 1000),
  /** SQL query to check connection status. */
  DATABASE_CHECK_CONNECTION: stringKey('database.checkConnection', ['CONFIG'], 'SELECT 1'),
  /** Store original HEX or string data as "raw" attribute in the corresponding position. */
  DATABASE_SAVE_ORIGINAL: booleanKey('database.saveOriginal', ['CONFIG']),
  /** Automatically register unknown devices in the database. */
  DATABASE_REGISTER_UNKNOWN: booleanKey('database.registerUnknown', ['CONFIG']),
  /** Default category for auto-registered devices. */
  DATABASE_REGISTER_UNKNOWN_DEFAULT_CATEGORY: stringKey('database.registerUnknown.defaultCategory', ['CONFIG']),
  /** The group id assigned to auto-registered devices. */
  DATABASE_REGISTER_UNKNOWN_DEFAULT_GROUP_ID: longKey('database.registerUnknown.defaultGroupId', ['CONFIG']),
  /** Automatically register unknown devices with regex filter. */
  DATABASE_REGISTER_UNKNOWN_REGEX: stringKey('database.registerUnknown.regex', ['CONFIG'], '\\w{3,15}'),
  /** Limit latest position and device position cache queries to a certain time period in seconds. */
  DATABASE_POSITION_PERIOD: longKey('database.positionPeriod', ['CONFIG'], 7776000),
  /** Store empty messages as positions. */
  DATABASE_SAVE_EMPTY: booleanKey('database.saveEmpty', ['CONFIG']),
  /** Maximum lifetime in milliseconds of a connection in the pool. */
  DATABASE_MAX_LIFETIME: integerKey('database.maxLifetime', ['CONFIG']),
  /** Flush interval for position inserts in milliseconds. */
  DATABASE_POSITION_BATCH_INTERVAL: longKey('database.positionBatchInterval', ['CONFIG'], 100),
  /** Maximum number of positions written in a single batch. */
  DATABASE_POSITION_BATCH_SIZE: integerKey('database.positionBatchSize', ['CONFIG'], 100),
  /** Maximum number of concurrent position batch writers. */
  DATABASE_POSITION_BATCH_THREADS: integerKey('database.positionBatchThreads', ['CONFIG'], 4),
  /**
   * Delay processing updates to device status and latest position by this many milliseconds, merging updates per
   * device.
   */
  DATABASE_DEVICE_UPDATE_INTERVAL: longKey('database.deviceUpdateInterval', ['CONFIG'], 0),
  /** Device limit for self registered users. */
  USERS_DEFAULT_DEVICE_LIMIT: integerKey('users.defaultDeviceLimit', ['CONFIG'], -1),
  /** Default user expiration for self registered users. */
  USERS_DEFAULT_EXPIRATION_DAYS: integerKey('users.defaultExpirationDays', ['CONFIG']),
  /** LDAP server URL. */
  LDAP_URL: stringKey('ldap.url', ['CONFIG']),
  /** LDAP server login. */
  LDAP_USER: stringKey('ldap.user', ['CONFIG']),
  /** LDAP server password. */
  LDAP_PASSWORD: stringKey('ldap.password', ['CONFIG']),
  /** Force LDAP authentication. */
  LDAP_FORCE: booleanKey('ldap.force', ['CONFIG']),
  /** LDAP user search base. */
  LDAP_BASE: stringKey('ldap.base', ['CONFIG']),
  /** LDAP attribute used as user id. */
  LDAP_ID_ATTRIBUTE: stringKey('ldap.idAttribute', ['CONFIG'], 'uid'),
  /** LDAP attribute used as username. */
  LDAP_NAME_ATTRIBUTE: stringKey('ldap.nameAttribute', ['CONFIG'], 'cn'),
  /** LDAP attribute used as user email. */
  LDAP_MAIN_ATTRIBUTE: stringKey('ldap.mailAttribute', ['CONFIG'], 'mail'),
  /** LDAP custom search filter. */
  LDAP_SEARCH_FILTER: stringKey('ldap.searchFilter', ['CONFIG']),
  /** LDAP custom admin search filter. */
  LDAP_ADMIN_FILTER: stringKey('ldap.adminFilter', ['CONFIG']),
  /** LDAP admin user group. */
  LDAP_ADMIN_GROUP: stringKey('ldap.adminGroup', ['CONFIG']),
  /** List of OpenID Connect clients for the built-in provider. */
  OPENID_CLIENTS: stringKey('openid.clients', ['CONFIG', 'USER']),
  /** Force OpenID Connect authentication. */
  OPENID_FORCE: booleanKey('openid.force', ['CONFIG']),
  /**
   * Allow new users authenticated via OpenID Connect to be auto-created even when the server registration setting
   * is disabled.
   */
  OPENID_ALLOW_REGISTRATION: booleanKey('openid.allowRegistration', ['CONFIG']),
  /** OpenID Connect Client ID. */
  OPENID_CLIENT_ID: stringKey('openid.clientId', ['CONFIG']),
  /** OpenID Connect Client Secret. */
  OPENID_CLIENT_SECRET: stringKey('openid.clientSecret', ['CONFIG']),
  /** OpenID Connect Issuer (Base) URL. */
  OPENID_ISSUER_URL: stringKey('openid.issuerUrl', ['CONFIG']),
  /** OpenID Connect Authorization URL. */
  OPENID_AUTH_URL: stringKey('openid.authUrl', ['CONFIG']),
  /** OpenID Connect Token URL. */
  OPENID_TOKEN_URL: stringKey('openid.tokenUrl', ['CONFIG']),
  /** OpenID Connect User Info URL. */
  OPENID_USERINFO_URL: stringKey('openid.userInfoUrl', ['CONFIG']),
  /** OpenID Connect group scope claim name. */
  OPENID_GROUPS_CLAIM_NAME: stringKey('openid.groupsClaimName', ['CONFIG'], 'groups'),
  /** OpenID Connect group to restrict access to. */
  OPENID_ALLOW_GROUP: stringKey('openid.allowGroup', ['CONFIG']),
  /** OpenID Connect group to grant admin access. */
  OPENID_ADMIN_GROUP: stringKey('openid.adminGroup', ['CONFIG']),
  /** If no data is reported by a device for the given amount of time, status changes from online to unknown. */
  STATUS_TIMEOUT: longKey('status.timeout', ['CONFIG'], 600),
  /** List of protocol names to ignore offline status. */
  STATUS_IGNORE_OFFLINE: stringKey('status.ignoreOffline', ['CONFIG']),
  /** Path to the media folder. */
  MEDIA_PATH: stringKey('media.path', ['CONFIG'], './media'),
  /**
   * Maximum size in bytes of a single media buffer (photo, audio or video) that a protocol decoder accumulates
   * from a device.
   */
  MEDIA_BUFFER_SIZE: integerKey('media.bufferSize', ['CONFIG'], 32 * 1024 * 1024),
  /** Optional parameter to specify a network interface for the web interface to bind to. */
  WEB_ADDRESS: stringKey('web.address', ['CONFIG']),
  /** Web interface TCP port number. */
  WEB_PORT: integerKey('web.port', ['CONFIG'], 8082),
  /** Path to the web app folder. */
  WEB_PATH: stringKey('web.path', ['CONFIG'], './web'),
  /** Path to a folder with overrides. */
  WEB_OVERRIDE: stringKey('web.override', ['CONFIG'], './override'),
  /** WebSocket connection timeout in milliseconds. */
  WEB_TIMEOUT: longKey('web.timeout', ['CONFIG'], 300000),
  /** Authentication session timeout in seconds. */
  WEB_SESSION_TIMEOUT: integerKey('web.sessionTimeout', ['CONFIG']),
  /** Enable database access console via '/console' URL. */
  WEB_CONSOLE: booleanKey('web.console', ['CONFIG']),
  /** Include stack traces in API error responses. */
  WEB_SHOW_STACK_TRACES: booleanKey('web.showStackTraces', ['CONFIG'], true),
  /** A token to log in as a virtual admin account. */
  WEB_SERVICE_ACCOUNT_TOKEN: stringKey('web.serviceAccountToken', ['CONFIG']),
  /** Cross-origin resource sharing origin header value. */
  WEB_ORIGIN: stringKey('web.origin', ['CONFIG']),
  /** Cache control header value. */
  WEB_CACHE_CONTROL: stringKey('web.cacheControl', ['CONFIG'], 'max-age=3600,public'),
  /** Path to localization files. */
  WEB_LOCALIZATION_PATH: stringKey('web.localizationPath', ['CONFIG'], './templates/translations'),
  /** Enable TOTP authentication on the server. */
  WEB_TOTP_ENABLE: booleanKey('totpEnable', ['SERVER']),
  /** Server attribute that indicates that TOTP authentication is required for new users. */
  WEB_TOTP_FORCE: booleanKey('totpForce', ['SERVER']),
  /** Host for raw data forwarding. */
  SERVER_FORWARD: stringKey('server.forward', ['CONFIG']),
  /** Raw data forwarding TCP connect timeout in milliseconds. */
  SERVER_FORWARD_CONNECT_TIMEOUT: integerKey('server.forward.connectTimeout', ['CONFIG'], 5000),
  /** Raw data forwarding TCP write timeout in milliseconds. */
  SERVER_FORWARD_WRITE_TIMEOUT: integerKey('server.forward.writeTimeout', ['CONFIG'], 5000),
  /** List of protocols to forward raw data for. */
  SERVER_FORWARD_PROTOCOLS: stringKey('server.forward.protocols', ['CONFIG']),
  /**
   * Connect timeout for the shared HTTP client in milliseconds, used for notifications and other outgoing HTTP
   * requests.
   */
  CLIENT_CONNECT_TIMEOUT: integerKey('client.connectTimeout', ['CONFIG'], 5000),
  /**
   * Read timeout for the shared HTTP client in milliseconds, used for notifications and other outgoing HTTP
   * requests.
   */
  CLIENT_READ_TIMEOUT: integerKey('client.readTimeout', ['CONFIG'], 5000),
  /** Position forwarding format. */
  FORWARD_TYPE: stringKey('forward.type', ['CONFIG'], 'url'),
  /** Position forwarding AMQP exchange. */
  FORWARD_EXCHANGE: stringKey('forward.exchange', ['CONFIG'], 'traccar'),
  /** Position forwarding Kafka topic or AMQP routing key. */
  FORWARD_TOPIC: stringKey('forward.topic', ['CONFIG'], 'positions'),
  /** URL to forward positions. */
  FORWARD_URL: stringKey('forward.url', ['CONFIG', 'DEVICE']),
  /** Additional HTTP header that can be used for authorization. */
  FORWARD_HEADER: stringKey('forward.header', ['CONFIG']),
  /** Enable position forwarding retries. */
  FORWARD_RETRY_ENABLE: booleanKey('forward.retry.enable', ['CONFIG']),
  /** Position forwarding retry first delay in milliseconds. */
  FORWARD_RETRY_DELAY: integerKey('forward.retry.delay', ['CONFIG'], 100),
  /** Position forwarding retry maximum retries. */
  FORWARD_RETRY_COUNT: integerKey('forward.retry.count', ['CONFIG'], 10),
  /** Position forwarding retry pending positions limit. */
  FORWARD_RETRY_LIMIT: integerKey('forward.retry.limit', ['CONFIG'], 100),
  /** Events forwarding format. */
  EVENT_FORWARD_TYPE: stringKey('event.forward.type', ['CONFIG'], 'json'),
  /** Events forwarding AMQP exchange. */
  EVENT_FORWARD_EXCHANGE: stringKey('event.forward.exchange', ['CONFIG'], 'traccar'),
  /** Events forwarding Kafka topic or AMQP routing key. */
  EVENT_FORWARD_TOPIC: stringKey('event.forward.topic', ['CONFIG'], 'events'),
  /** Events forwarding URL. */
  EVENT_FORWARD_URL: stringKey('event.forward.url', ['CONFIG']),
  /** Events forwarding headers. */
  EVENT_FORWARD_HEADERS: stringKey('event.forward.header', ['CONFIG']),
  /** Root folder for all template files. */
  TEMPLATES_ROOT: stringKey('templates.root', ['CONFIG'], 'templates'),
  /** Log emails instead of sending them via SMTP. */
  MAIL_DEBUG: booleanKey('mail.debug', ['CONFIG']),
  /** Restrict global SMTP configuration to system messages only (e.g. */
  MAIL_SMTP_SYSTEM_ONLY: booleanKey('mail.smtp.systemOnly', ['CONFIG']),
  /** Force SMTP settings from the config file and ignore user attributes. */
  MAIL_SMTP_IGNORE_USER_CONFIG: booleanKey('mail.smtp.ignoreUserConfig', ['CONFIG']),
  /** The SMTP server to connect to. */
  MAIL_SMTP_HOST: stringKey('mail.smtp.host', ['CONFIG', 'USER']),
  /** The SMTP server port to connect. */
  MAIL_SMTP_PORT: integerKey('mail.smtp.port', ['CONFIG', 'USER'], 25),
  /** Email transport protocol. */
  MAIL_TRANSPORT_PROTOCOL: stringKey('mail.transport.protocol', ['CONFIG', 'USER'], 'smtp'),
  /**
   * If true, enables the use of the STARTTLS command (if supported by the server) to switch the connection to a
   * TLS-protected connection before issuing any login commands.
   */
  MAIL_SMTP_STARTTLS_ENABLE: booleanKey('mail.smtp.starttls.enable', ['CONFIG', 'USER']),
  /** If true, requires the use of the STARTTLS command. */
  MAIL_SMTP_STARTTLS_REQUIRED: booleanKey('mail.smtp.starttls.required', ['CONFIG', 'USER']),
  /** If set to true, use SSL to connect and use the SSL port by default. */
  MAIL_SMTP_SSL_ENABLE: booleanKey('mail.smtp.ssl.enable', ['CONFIG', 'USER']),
  /** If set to "*", all hosts are trusted. */
  MAIL_SMTP_SSL_TRUST: stringKey('mail.smtp.ssl.trust', ['CONFIG', 'USER']),
  /** Specifies the SSL protocols that will be enabled for SSL connections. */
  MAIL_SMTP_SSL_PROTOCOLS: stringKey('mail.smtp.ssl.protocols', ['CONFIG', 'USER']),
  /** SMTP connection username. */
  MAIL_SMTP_USERNAME: stringKey('mail.smtp.username', ['CONFIG', 'USER']),
  /** SMTP connection password. */
  MAIL_SMTP_PASSWORD: stringKey('mail.smtp.password', ['CONFIG', 'USER']),
  /** Email address to use for SMTP MAIL command. */
  MAIL_SMTP_FROM: stringKey('mail.smtp.from', ['CONFIG', 'USER']),
  /** The personal name for the email from address. */
  MAIL_SMTP_FROM_NAME: stringKey('mail.smtp.fromName', ['CONFIG', 'USER']),
  /** SMTP connect, read and write timeout in milliseconds. */
  MAIL_SMTP_TIMEOUT: integerKey('mail.smtp.timeout', ['CONFIG'], 5000),
  /** SMS API service full URL. */
  SMS_HTTP_URL: stringKey('sms.http.url', ['CONFIG']),
  /** SMS API authorization header name. */
  SMS_HTTP_AUTHORIZATION_HEADER: stringKey('sms.http.authorizationHeader', ['CONFIG'], 'Authorization'),
  /** SMS API authorization header value. */
  SMS_HTTP_AUTHORIZATION: stringKey('sms.http.authorization', ['CONFIG']),
  /** SMS API basic authentication user. */
  SMS_HTTP_USER: stringKey('sms.http.user', ['CONFIG']),
  /** SMS API basic authentication password. */
  SMS_HTTP_PASSWORD: stringKey('sms.http.password', ['CONFIG']),
  /** SMS API body template. */
  SMS_HTTP_TEMPLATE: stringKey('sms.http.template', ['CONFIG']),
  /** AWS Access Key with SNS permission. */
  SMS_AWS_ACCESS: stringKey('sms.aws.access', ['CONFIG']),
  /** AWS Secret Access Key with SNS permission. */
  SMS_AWS_SECRET: stringKey('sms.aws.secret', ['CONFIG']),
  /** AWS Region for SNS service. */
  SMS_AWS_REGION: stringKey('sms.aws.region', ['CONFIG']),
  /** Command sender type for the device. */
  COMMAND_SENDER: stringKey('command.sender', ['DEVICE']),
  /** Firebase service account JSON for push commands. */
  COMMAND_CLIENT_SERVICE_ACCOUNT: stringKey('command.client.serviceAccount', ['CONFIG']),
  /** Enable Google Find Hub command sender. */
  COMMAND_FIND_HUB_ENABLE: booleanKey('command.findHub.enable', ['CONFIG'], false),
  /** Google Find Hub service URL. */
  COMMAND_FIND_HUB_URL: stringKey('command.findHub.url', ['DEVICE']),
  /** Google Find Hub service API key. */
  COMMAND_FIND_HUB_KEY: stringKey('command.findHub.key', ['DEVICE']),
  /** Enabled notification options. */
  NOTIFICATOR_TYPES: stringKey('notificator.types', ['CONFIG'], 'web,mail,command'),
  /** If the event time is too old, we should not send notifications. */
  NOTIFICATOR_TIME_THRESHOLD: longKey('notificator.timeThreshold', ['CONFIG'], 15 * 60 * 1000),
  /** Traccar notification API key. */
  NOTIFICATOR_TRACCAR_KEY: stringKey('notificator.traccar.key', ['CONFIG']),
  /** Firebase service account JSON for push notifications. */
  NOTIFICATOR_FIREBASE_SERVICE_ACCOUNT: stringKey('notificator.firebase.serviceAccount', ['CONFIG']),
  /** Firebase message delivery mode. */
  NOTIFICATOR_FIREBASE_MODE: stringKey('notificator.firebase.mode', ['CONFIG'], 'direct'),
  /** Pushover notification user name. */
  NOTIFICATOR_PUSHOVER_USER: stringKey('notificator.pushover.user', ['CONFIG']),
  /** Pushover notification user token. */
  NOTIFICATOR_PUSHOVER_TOKEN: stringKey('notificator.pushover.token', ['CONFIG']),
  /** Telegram notification API key. */
  NOTIFICATOR_TELEGRAM_KEY: stringKey('notificator.telegram.key', ['CONFIG']),
  /** Telegram notification chat id to post messages to. */
  NOTIFICATOR_TELEGRAM_CHAT_ID: stringKey('notificator.telegram.chatId', ['CONFIG']),
  /** Telegram notification send location message. */
  NOTIFICATOR_TELEGRAM_SEND_LOCATION: booleanKey('notificator.telegram.sendLocation', ['CONFIG', 'USER']),
  /** Telegram notification proxy URL. */
  NOTIFICATOR_TELEGRAM_PROXY_URL: stringKey('notificator.telegram.proxy.url', ['CONFIG']),
  /** Telegram notification base URL. */
  NOTIFICATOR_TELEGRAM_BASE_URL: stringKey('notificator.telegram.base.url', ['CONFIG']),
  /** WhatsApp Cloud API permanent access token. */
  NOTIFICATOR_WHATSAPP_TOKEN: stringKey('notificator.whatsapp.token', ['CONFIG']),
  /** WhatsApp Cloud API phone number id. */
  NOTIFICATOR_WHATSAPP_PHONE_NUMBER_ID: stringKey('notificator.whatsapp.phoneNumberId', ['CONFIG']),
  /** WhatsApp Cloud API template name. */
  NOTIFICATOR_WHATSAPP_TEMPLATE_NAME: stringKey('notificator.whatsapp.templateName', ['CONFIG']),
  /** WhatsApp Cloud API template language code. */
  NOTIFICATOR_WHATSAPP_TEMPLATE_LANGUAGE: stringKey('notificator.whatsapp.templateLanguage', ['CONFIG'], 'en_US'),
  /** Enable user expiration email notification. */
  NOTIFICATION_EXPIRATION_USER: booleanKey('notification.expiration.user', ['CONFIG']),
  /** User expiration reminder. */
  NOTIFICATION_EXPIRATION_USER_REMINDER: longKey('notification.expiration.user.reminder', ['CONFIG']),
  /** Enable device expiration email notification. */
  NOTIFICATION_EXPIRATION_DEVICE: booleanKey('notification.expiration.device', ['CONFIG']),
  /** Device expiration reminder. */
  NOTIFICATION_EXPIRATION_DEVICE_REMINDER: longKey('notification.expiration.device.reminder', ['CONFIG']),
  /** Block notifications for specific users. */
  NOTIFICATION_BLOCK_USERS: stringKey('notification.block.users', ['CONFIG']),
  /** Enable server-side Excel report generation for downloads and email attachments. */
  REPORT_EXCEL_ENABLED: booleanKey('report.excel.enabled', ['CONFIG']),
  /** Maximum time period for reports in seconds. */
  REPORT_PERIOD_LIMIT: longKey('report.periodLimit', ['CONFIG']),
  /** Maximum number of positions returned by a single history or export request. */
  REPORT_MAX_POSITIONS: integerKey('report.maxPositions', ['CONFIG'], 50000),
  /** Maximum number of rows in a trips or stops report for on-demand geocoding, across all devices. */
  REPORT_GEOCODER_LIMIT: integerKey('report.geocoderLimit', ['CONFIG'], 50),
  /** Time threshold for fast reports. */
  REPORT_FAST_THRESHOLD: longKey('report.fastThreshold', ['CONFIG'], 86400),
  /** Enable new trips calculation logic. */
  REPORT_TRIP_NEW_LOGIC: booleanKey('report.trip.newLogic', ['CONFIG'], true),
  /** Distances above the minimum are considered trips. */
  REPORT_TRIP_MIN_DISTANCE: longKey('report.trip.minDistance', ['CONFIG', 'DEVICE'], 200),
  /** If the device doesn't move for the minimum duration, it is considered a stop. */
  REPORT_TRIP_MIN_DURATION: longKey('report.trip.minDuration', ['CONFIG', 'DEVICE'], 180),
  /** Gaps of more than specified time are treated as stop/trip/stop based on average speed. */
  REPORT_TRIP_STOP_GAP: longKey('report.trip.stopGap', ['CONFIG', 'DEVICE'], 3600),
  /** Trips less than minimal duration and minimal distance are ignored. */
  REPORT_TRIP_MINIMAL_TRIP_DISTANCE: longKey('report.trip.minimalTripDistance', ['CONFIG', 'DEVICE'], 500),
  /** Trips less than minimal duration and minimal distance are ignored. */
  REPORT_TRIP_MINIMAL_TRIP_DURATION: longKey('report.trip.minimalTripDuration', ['CONFIG', 'DEVICE'], 300),
  /** Parking shorter than the minimum duration does not split a trip. */
  REPORT_TRIP_MINIMAL_PARKING_DURATION: longKey('report.trip.minimalParkingDuration', ['CONFIG', 'DEVICE'], 300),
  /** Gaps of more than specified time are counted as stops. */
  REPORT_TRIP_MINIMAL_NO_DATA_DURATION: longKey('report.trip.minimalNoDataDuration', ['CONFIG', 'DEVICE'], 3600),
  /** Flag to enable ignition use for trips calculation. */
  REPORT_TRIP_USE_IGNITION: booleanKey('report.trip.useIgnition', ['CONFIG', 'DEVICE'], false),
  /** Ignore odometer value reported by the device and use server-calculated total distance instead. */
  REPORT_IGNORE_ODOMETER: booleanKey('report.ignoreOdometer', ['CONFIG', 'DEVICE'], false),
  /** Boolean flag to enable or disable position filtering. */
  FILTER_ENABLE: booleanKey('filter.enable', ['CONFIG'], true),
  /** Filter positions outside the device calendar. */
  FILTER_CALENDAR: booleanKey('filter.calendar', ['CONFIG', 'DEVICE']),
  /** Filter invalid (valid field is set to false) positions. */
  FILTER_INVALID: booleanKey('filter.invalid', ['CONFIG', 'DEVICE']),
  /** Filter zero coordinates. */
  FILTER_ZERO: booleanKey('filter.zero', ['CONFIG', 'DEVICE']),
  /** Filter duplicate records (duplicates are detected by time value). */
  FILTER_DUPLICATE: booleanKey('filter.duplicate', ['CONFIG', 'DEVICE']),
  /** Filter messages that do not have GPS location. */
  FILTER_OUTDATED: booleanKey('filter.outdated', ['CONFIG', 'DEVICE']),
  /** Filter records with fix or device time in the future. */
  FILTER_FUTURE: longKey('filter.future', ['CONFIG', 'DEVICE'], 86400),
  /** Filter records with fix or device time in the past. */
  FILTER_PAST: longKey('filter.past', ['CONFIG', 'DEVICE']),
  /** Filter positions with accuracy less than specified value in meters. */
  FILTER_ACCURACY: integerKey('filter.accuracy', ['CONFIG', 'DEVICE']),
  /** Filter cell and wifi locations that are coming from geolocation provider. */
  FILTER_APPROXIMATE: booleanKey('filter.approximate', ['CONFIG', 'DEVICE']),
  /** Filter positions with exactly zero speed values. */
  FILTER_STATIC: booleanKey('filter.static', ['CONFIG', 'DEVICE']),
  /** Filter records by distance. */
  FILTER_DISTANCE: integerKey('filter.distance', ['CONFIG', 'DEVICE']),
  /** Filter records by Maximum Speed value in knots. */
  FILTER_MAX_SPEED: integerKey('filter.maxSpeed', ['CONFIG', 'DEVICE']),
  /** Filter position if time from previous position is less than specified value in seconds. */
  FILTER_MIN_PERIOD: integerKey('filter.minPeriod', ['CONFIG', 'DEVICE']),
  /** Throttle positions if the daily limit is exceeded for the device. */
  FILTER_DAILY_LIMIT: integerKey('filter.dailyLimit', ['CONFIG', 'DEVICE']),
  /** Throttle positions if the daily stored position limit is reached across all devices on this server. */
  FILTER_GLOBAL_DAILY_LIMIT: integerKey('filter.globalDailyLimit', ['CONFIG']),
  /** Throttling interval if the device or global daily limit is exceeded. */
  FILTER_DAILY_LIMIT_INTERVAL: integerKey('filter.dailyLimitInterval', ['CONFIG', 'DEVICE']),
  /** Time limit for filtering in seconds. */
  FILTER_SKIP_LIMIT: longKey('filter.skipLimit', ['CONFIG', 'DEVICE']),
  /** List of attributes that prevent filtering. */
  FILTER_SKIP_ATTRIBUTES: stringKey('filter.skipAttributes', ['CONFIG', 'DEVICE'], ''),
  /** Override device time. */
  TIME_OVERRIDE: stringKey('time.override', ['CONFIG', 'DEVICE']),
  /** List of protocols to enable. */
  PROTOCOLS_ENABLE: stringKey('protocols.enable', ['CONFIG']),
  /** Default transport when initializing protocol settings in the database: TCP, UDP, ALL, or DISABLED. */
  PROTOCOLS_DEFAULT_TRANSPORT: stringKey('protocols.defaultTransport', ['CONFIG'], 'ALL'),
  /** List of protocols for overriding time. */
  TIME_PROTOCOLS: stringKey('time.protocols', ['CONFIG']),
  /**
   * Replaces coordinates with the last known coordinates if the change is less than 'coordinates.minError' meters
   * or more than 'coordinates.maxError' meters.
   */
  COORDINATES_FILTER: booleanKey('coordinates.filter', ['CONFIG']),
  /** Replace coordinates of invalid (valid field is set to false) positions with the last known coordinates. */
  COORDINATES_FILTER_INVALID: booleanKey('coordinates.filterInvalid', ['CONFIG'], false),
  /** Distance in meters. */
  COORDINATES_MIN_ERROR: integerKey('coordinates.minError', ['CONFIG']),
  /** Distance in meters. */
  COORDINATES_MAX_ERROR: integerKey('coordinates.maxError', ['CONFIG']),
  /** Enable saving device IP address information. */
  PROCESSING_REMOTE_ADDRESS_ENABLE: booleanKey('processing.remoteAddress.enable', ['CONFIG']),
  /** Use linked driver id for positions if a device does not send driver id. */
  PROCESSING_USE_LINKED_DRIVER: booleanKey('processing.useLinkedDriver', ['CONFIG']),
  /** Enable copying of missing attributes from last position to the current one. */
  PROCESSING_COPY_ATTRIBUTES_ENABLE: booleanKey('processing.copyAttributes.enable', ['CONFIG']),
  /** List of attributes to copy. */
  PROCESSING_COPY_ATTRIBUTES: stringKey('processing.copyAttributes', ['CONFIG', 'DEVICE']),
  /** Include device attributes in the computed attribute context. */
  PROCESSING_COMPUTED_ATTRIBUTES_DEVICE_ATTRIBUTES: booleanKey(
    'processing.computedAttributes.deviceAttributes', ['CONFIG']),
  /** Include last position attributes in the computed attribute context. */
  PROCESSING_COMPUTED_ATTRIBUTES_LAST_ATTRIBUTES: booleanKey(
    'processing.computedAttributes.lastAttributes', ['CONFIG']),
  /** Maximum number of parsed computed attribute expressions to cache. */
  PROCESSING_COMPUTED_ATTRIBUTES_CACHE_SIZE: integerKey('processing.computedAttributes.cacheSize', ['CONFIG'], 128),
  /** Cache computed attribute expressions shorter than this number of characters. */
  PROCESSING_COMPUTED_ATTRIBUTES_CACHE_THRESHOLD: integerKey(
    'processing.computedAttributes.cacheThreshold', ['CONFIG'], 1024),
  /** Enable local variables declaration. */
  PROCESSING_COMPUTED_ATTRIBUTES_LOCAL_VARIABLES: booleanKey(
    'processing.computedAttributes.localVariables', ['CONFIG']),
  /** Enable loop processing. */
  PROCESSING_COMPUTED_ATTRIBUTES_LOOPS: booleanKey('processing.computedAttributes.loops', ['CONFIG']),
  /** Enable new instance creation. */
  PROCESSING_COMPUTED_ATTRIBUTES_NEW_INSTANCE_CREATION: booleanKey(
    'processing.computedAttributes.newInstanceCreation', ['CONFIG']),
  /** Boolean flag to enable or disable reverse geocoder. */
  GEOCODER_ENABLE: booleanKey('geocoder.enable', ['CONFIG'], true),
  /** Reverse geocoder type. */
  GEOCODER_TYPE: stringKey('geocoder.type', ['CONFIG'], 'locationiq'),
  /** Geocoder server URL. */
  GEOCODER_URL: stringKey('geocoder.url', ['CONFIG']),
  /** Provider API key. */
  GEOCODER_KEY: stringKey('geocoder.key', ['CONFIG']),
  /** Language parameter for providers that support localization (e.g. */
  GEOCODER_LANGUAGE: stringKey('geocoder.language', ['CONFIG']),
  /** Address format string. */
  GEOCODER_FORMAT: stringKey('geocoder.format', ['CONFIG']),
  /** Cache size for geocoding results. */
  GEOCODER_CACHE_SIZE: integerKey('geocoder.cacheSize', ['CONFIG']),
  /** Disable automatic reverse geocoding requests for all positions. */
  GEOCODER_IGNORE_POSITIONS: booleanKey('geocoder.ignorePositions', ['CONFIG'], true),
  /** Optional parameter to specify minimum distance for new reverse geocoding request. */
  GEOCODER_REUSE_DISTANCE: integerKey('geocoder.reuseDistance', ['CONFIG']),
  /** Perform geocoding when preparing reports and sending notifications. */
  GEOCODER_ON_REQUEST: booleanKey('geocoder.onRequest', ['CONFIG'], true),
  /** Boolean flag to enable map matcher. */
  MAP_MATCHER_ENABLE: booleanKey('mapMatcher.enable', ['CONFIG']),
  /** Map matcher provider type. */
  MAP_MATCHER_TYPE: stringKey('mapMatcher.type', ['CONFIG'], 'traccar'),
  /** Map matcher service URL. */
  MAP_MATCHER_URL: stringKey('mapMatcher.url', ['CONFIG']),
  /** Map matcher provider API key. */
  MAP_MATCHER_KEY: stringKey('mapMatcher.key', ['CONFIG']),
  /** Boolean flag to enable LBS location resolution. */
  GEOLOCATION_ENABLE: booleanKey('geolocation.enable', ['CONFIG']),
  /** Provider to use for LBS location. */
  GEOLOCATION_TYPE: stringKey('geolocation.type', ['CONFIG']),
  /** Geolocation provider API URL address. */
  GEOLOCATION_URL: stringKey('geolocation.url', ['CONFIG']),
  /** Provider API key. */
  GEOLOCATION_KEY: stringKey('geolocation.key', ['CONFIG']),
  /** Boolean flag to apply geolocation to invalid positions. */
  GEOLOCATION_PROCESS_INVALID_POSITIONS: booleanKey('geolocation.processInvalidPositions', ['CONFIG']),
  /** Reuse last geolocation result if network details have not changed. */
  GEOLOCATION_REUSE: booleanKey('geolocation.reuse', ['CONFIG']),
  /** Process geolocation only when Wi-Fi information is available. */
  GEOLOCATION_REQUIRE_WIFI: booleanKey('geolocation.requireWifi', ['CONFIG']),
  /** Default MCC value to use if device doesn't report MCC. */
  GEOLOCATION_MCC: integerKey('geolocation.mcc', ['CONFIG']),
  /** Default MNC value to use if device doesn't report MNC. */
  GEOLOCATION_MNC: integerKey('geolocation.mnc', ['CONFIG']),
  /** Boolean flag to enable speed limit API to get speed limit values depending on location. */
  SPEED_LIMIT_ENABLE: booleanKey('speedLimit.enable', ['CONFIG']),
  /** Provider to use for speed limit. */
  SPEED_LIMIT_TYPE: stringKey('speedLimit.type', ['CONFIG']),
  /** Speed limit provider API URL address. */
  SPEED_LIMIT_URL: stringKey('speedLimit.url', ['CONFIG']),
  /** Search radius for speed limit. */
  SPEED_LIMIT_ACCURACY: integerKey('speedLimit.accuracy', ['CONFIG'], 100),
  /** Override latitude sign / hemisphere. */
  LOCATION_LATITUDE_HEMISPHERE: stringKey('location.latitudeHemisphere', ['CONFIG']),
  /** Override longitude sign / hemisphere. */
  LOCATION_LONGITUDE_HEMISPHERE: stringKey('location.longitudeHemisphere', ['CONFIG']),
  /** Jetty request log path. */
  WEB_REQUEST_LOG_PATH: stringKey('web.requestLog.path', ['CONFIG']),
  /** Set the number of days before rotated request log files are deleted. */
  WEB_REQUEST_LOG_RETAIN_DAYS: integerKey('web.requestLog.retainDays', ['CONFIG']),
  /** Disable systemd health checks. */
  WEB_DISABLE_HEALTH_CHECK: booleanKey('web.disableHealthCheck', ['CONFIG']),
  /** If this parameter is set, Traccar will monitor drops in the number of stored messages. */
  WEB_HEALTH_CHECK_DROP_THRESHOLD: doubleKey('web.healthCheck.dropThreshold', ['CONFIG']),
  /** Sets SameSite cookie attribute value. */
  WEB_SAME_SITE_COOKIE: stringKey('web.sameSiteCookie', ['CONFIG']),
  /** Enables persisting Jetty sessions to the database. */
  WEB_PERSIST_SESSION: booleanKey('web.persistSession', ['CONFIG']),
  /** Public URL for the web app. */
  WEB_URL: stringKey('web.url', ['CONFIG']),
  /** Show logs from unknown devices. */
  WEB_SHOW_UNKNOWN_DEVICES: booleanKey('web.showUnknownDevices', ['CONFIG']),
  /** Enable commands for a shared device. */
  WEB_SHARE_DEVICE_COMMANDS: booleanKey('web.shareDevice.commands', ['CONFIG']),
  /** Enable reports for a shared device. */
  WEB_SHARE_DEVICE_REPORTS: booleanKey('web.shareDevice.reports', ['CONFIG']),
  /** Enable MCP service. */
  WEB_MCP_ENABLE: booleanKey('web.mcp.enable', ['CONFIG']),
  /** Output logging to the standard terminal output instead of a log file. */
  LOGGER_CONSOLE: booleanKey('logger.console', ['CONFIG']),
  /** Log executed SQL queries. */
  LOGGER_QUERIES: booleanKey('logger.queries', ['CONFIG']),
  /** Log file name. */
  LOGGER_FILE: stringKey('logger.file', ['CONFIG'], './logs/tracker-server.log'),
  /** Logging level. */
  LOGGER_LEVEL: stringKey('logger.level', ['CONFIG'], 'info'),
  /** Print full exception traces. */
  LOGGER_FULL_STACK_TRACES: booleanKey('logger.fullStackTraces', ['CONFIG']),
  /** Create a new log file daily. */
  LOGGER_ROTATE: booleanKey('logger.rotate', ['CONFIG'], true),
  /** If all bytes are printable characters, log network data as text instead of HEX. */
  LOGGER_TEXT_PROTOCOL: booleanKey('logger.decodeTextData', ['CONFIG'], true),
  /** Log file rotation interval. */
  LOGGER_ROTATE_INTERVAL: stringKey('logger.rotate.interval', ['CONFIG'], 'day'),
  /** A list of position attributes to log. */
  LOGGER_ATTRIBUTES: stringKey('logger.attributes', ['CONFIG'], 'time,position,speed,course,accuracy,result'),
  /** Broadcast method. */
  BROADCAST_TYPE: stringKey('broadcast.type', ['CONFIG']),
  /** Multicast interface. */
  BROADCAST_INTERFACE: stringKey('broadcast.interface', ['CONFIG']),
  /** Multicast address or Redis URL for broadcasting synchronization events. */
  BROADCAST_ADDRESS: stringKey('broadcast.address', ['CONFIG']),
  /** Multicast port for broadcasting synchronization events. */
  BROADCAST_PORT: integerKey('broadcast.port', ['CONFIG']),
  /** Flag to mark secondary servers. */
  BROADCAST_SECONDARY: booleanKey('broadcast.secondary', ['CONFIG']),
} as const;
