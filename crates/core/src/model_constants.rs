// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2019 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use super::model::{Command, Position};

impl Position {
    pub const KEY_ORIGINAL: &str = "raw";
    pub const KEY_INDEX: &str = "index";
    pub const KEY_HDOP: &str = "hdop";
    pub const KEY_VDOP: &str = "vdop";
    pub const KEY_PDOP: &str = "pdop";
    /// in use
    pub const KEY_SATELLITES: &str = "sat";
    pub const KEY_SATELLITES_VISIBLE: &str = "satVisible";
    pub const KEY_RSSI: &str = "rssi";
    pub const KEY_GPS: &str = "gps";
    pub const KEY_ROAMING: &str = "roaming";
    pub const KEY_EVENT: &str = "event";
    pub const KEY_ALARM: &str = "alarm";
    pub const KEY_STATUS: &str = "status";
    /// meters
    pub const KEY_ODOMETER: &str = "odometer";
    /// meters
    pub const KEY_ODOMETER_SERVICE: &str = "serviceOdometer";
    /// meters
    pub const KEY_ODOMETER_TRIP: &str = "tripOdometer";
    /// milliseconds
    pub const KEY_HOURS: &str = "hours";
    pub const KEY_STEPS: &str = "steps";
    pub const KEY_HEART_RATE: &str = "heartRate";
    pub const KEY_INPUT: &str = "input";
    pub const KEY_OUTPUT: &str = "output";
    pub const KEY_IMAGE: &str = "image";
    pub const KEY_VIDEO: &str = "video";
    pub const KEY_AUDIO: &str = "audio";
    /// volts
    pub const KEY_POWER: &str = "power";
    /// volts
    pub const KEY_BATTERY: &str = "battery";
    /// percentage
    pub const KEY_BATTERY_LEVEL: &str = "batteryLevel";
    /// liters
    pub const KEY_FUEL: &str = "fuel";
    /// liters
    pub const KEY_FUEL_USED: &str = "fuelUsed";
    /// liters/hour
    pub const KEY_FUEL_CONSUMPTION: &str = "fuelConsumption";
    /// percentage
    pub const KEY_FUEL_LEVEL: &str = "fuelLevel";
    /// kwh
    pub const KEY_ENERGY: &str = "energy";
    /// percentage
    pub const KEY_ENERGY_LEVEL: &str = "energyLevel";
    pub const KEY_VERSION_FW: &str = "versionFw";
    pub const KEY_VERSION_HW: &str = "versionHw";
    pub const KEY_TYPE: &str = "type";
    pub const KEY_IGNITION: &str = "ignition";
    pub const KEY_BUSINESS: &str = "business";
    pub const KEY_FLAGS: &str = "flags";
    pub const KEY_ANTENNA: &str = "antenna";
    pub const KEY_CHARGE: &str = "charge";
    pub const KEY_IP: &str = "ip";
    pub const KEY_ARCHIVE: &str = "archive";
    /// meters
    pub const KEY_DISTANCE: &str = "distance";
    /// meters
    pub const KEY_TOTAL_DISTANCE: &str = "totalDistance";
    pub const KEY_RPM: &str = "rpm";
    pub const KEY_VIN: &str = "vin";
    pub const KEY_APPROXIMATE: &str = "approximate";
    pub const KEY_THROTTLE: &str = "throttle";
    pub const KEY_MOTION: &str = "motion";
    pub const KEY_ARMED: &str = "armed";
    pub const KEY_GEOFENCE: &str = "geofence";
    pub const KEY_ACCELERATION: &str = "acceleration";
    pub const KEY_HUMIDITY: &str = "humidity";
    /// celsius
    pub const KEY_DEVICE_TEMP: &str = "deviceTemp";
    /// celsius
    pub const KEY_COOLANT_TEMP: &str = "coolantTemp";
    pub const KEY_ENGINE_LOAD: &str = "engineLoad";
    pub const KEY_ENGINE_TEMP: &str = "engineTemp";
    pub const KEY_OPERATOR: &str = "operator";
    pub const KEY_COMMAND: &str = "command";
    pub const KEY_BLOCKED: &str = "blocked";
    pub const KEY_LOCK: &str = "lock";
    pub const KEY_DOOR: &str = "door";
    pub const KEY_AXLE_WEIGHT: &str = "axleWeight";
    pub const KEY_G_SENSOR: &str = "gSensor";
    pub const KEY_ICCID: &str = "iccid";
    pub const KEY_PHONE: &str = "phone";
    pub const KEY_SPEED_LIMIT: &str = "speedLimit";
    pub const KEY_DRIVING_TIME: &str = "drivingTime";
    pub const KEY_DTCS: &str = "dtcs";
    /// km/h
    pub const KEY_OBD_SPEED: &str = "obdSpeed";
    /// meters
    pub const KEY_OBD_ODOMETER: &str = "obdOdometer";
    pub const KEY_RESULT: &str = "result";
    pub const KEY_DRIVER_UNIQUE_ID: &str = "driverUniqueId";
    pub const KEY_CARD: &str = "card";
    pub const PREFIX_TEMP: &str = "temp";
    pub const PREFIX_ADC: &str = "adc";
    pub const PREFIX_IO: &str = "io";
    pub const PREFIX_COUNT: &str = "count";
    pub const PREFIX_IN: &str = "in";
    pub const PREFIX_OUT: &str = "out";
    pub const ALARM_GENERAL: &str = "general";
    pub const ALARM_SOS: &str = "sos";
    pub const ALARM_VIBRATION: &str = "vibration";
    pub const ALARM_MOVEMENT: &str = "movement";
    pub const ALARM_LOW_SPEED: &str = "lowspeed";
    pub const ALARM_OVERSPEED: &str = "overspeed";
    pub const ALARM_FALL_DOWN: &str = "fallDown";
    pub const ALARM_LOW_POWER: &str = "lowPower";
    pub const ALARM_LOW_BATTERY: &str = "lowBattery";
    pub const ALARM_FAULT: &str = "fault";
    pub const ALARM_POWER_OFF: &str = "powerOff";
    pub const ALARM_POWER_ON: &str = "powerOn";
    pub const ALARM_DOOR: &str = "door";
    pub const ALARM_LOCK: &str = "lock";
    pub const ALARM_UNLOCK: &str = "unlock";
    pub const ALARM_GEOFENCE: &str = "geofence";
    pub const ALARM_GEOFENCE_ENTER: &str = "geofenceEnter";
    pub const ALARM_GEOFENCE_EXIT: &str = "geofenceExit";
    pub const ALARM_GPS_ANTENNA_CUT: &str = "gpsAntennaCut";
    pub const ALARM_ACCIDENT: &str = "accident";
    pub const ALARM_TOW: &str = "tow";
    pub const ALARM_IDLE: &str = "idle";
    pub const ALARM_HIGH_RPM: &str = "highRpm";
    pub const ALARM_ACCELERATION: &str = "hardAcceleration";
    pub const ALARM_BRAKING: &str = "hardBraking";
    pub const ALARM_CORNERING: &str = "hardCornering";
    pub const ALARM_LANE_CHANGE: &str = "laneChange";
    pub const ALARM_FATIGUE_DRIVING: &str = "fatigueDriving";
    pub const ALARM_POWER_CUT: &str = "powerCut";
    pub const ALARM_POWER_RESTORED: &str = "powerRestored";
    pub const ALARM_JAMMING: &str = "jamming";
    pub const ALARM_TEMPERATURE: &str = "temperature";
    pub const ALARM_PARKING: &str = "parking";
    pub const ALARM_BONNET: &str = "bonnet";
    pub const ALARM_FOOT_BRAKE: &str = "footBrake";
    pub const ALARM_FUEL_LEAK: &str = "fuelLeak";
    pub const ALARM_TAMPERING: &str = "tampering";
    pub const ALARM_REMOVING: &str = "removing";
}

impl Command {
    pub const TYPE_CUSTOM: &str = "custom";
    pub const TYPE_IDENTIFICATION: &str = "deviceIdentification";
    pub const TYPE_POSITION_SINGLE: &str = "positionSingle";
    pub const TYPE_POSITION_PERIODIC: &str = "positionPeriodic";
    pub const TYPE_POSITION_STOP: &str = "positionStop";
    pub const TYPE_ENGINE_STOP: &str = "engineStop";
    pub const TYPE_ENGINE_RESUME: &str = "engineResume";
    pub const TYPE_ALARM_ARM: &str = "alarmArm";
    pub const TYPE_ALARM_DISARM: &str = "alarmDisarm";
    pub const TYPE_ALARM_DISMISS: &str = "alarmDismiss";
    pub const TYPE_SET_TIMEZONE: &str = "setTimezone";
    pub const TYPE_REQUEST_PHOTO: &str = "requestPhoto";
    pub const TYPE_POWER_OFF: &str = "powerOff";
    pub const TYPE_REBOOT_DEVICE: &str = "rebootDevice";
    pub const TYPE_FACTORY_RESET: &str = "factoryReset";
    pub const TYPE_SEND_SMS: &str = "sendSms";
    pub const TYPE_SEND_USSD: &str = "sendUssd";
    pub const TYPE_SOS_NUMBER: &str = "sosNumber";
    pub const TYPE_SILENCE_TIME: &str = "silenceTime";
    pub const TYPE_SET_PHONEBOOK: &str = "setPhonebook";
    pub const TYPE_MESSAGE: &str = "message";
    pub const TYPE_VOICE_MESSAGE: &str = "voiceMessage";
    pub const TYPE_OUTPUT_CONTROL: &str = "outputControl";
    pub const TYPE_VOICE_MONITORING: &str = "voiceMonitoring";
    pub const TYPE_SET_AGPS: &str = "setAgps";
    pub const TYPE_SET_INDICATOR: &str = "setIndicator";
    pub const TYPE_CONFIGURATION: &str = "configuration";
    pub const TYPE_GET_VERSION: &str = "getVersion";
    pub const TYPE_FIRMWARE_UPDATE: &str = "firmwareUpdate";
    pub const TYPE_SET_CONNECTION: &str = "setConnection";
    pub const TYPE_SET_ODOMETER: &str = "setOdometer";
    pub const TYPE_GET_MODEM_STATUS: &str = "getModemStatus";
    pub const TYPE_GET_DEVICE_STATUS: &str = "getDeviceStatus";
    pub const TYPE_SET_SPEED_LIMIT: &str = "setSpeedLimit";
    pub const TYPE_MODE_POWER_SAVING: &str = "modePowerSaving";
    pub const TYPE_MODE_DEEP_SLEEP: &str = "modeDeepSleep";
    pub const TYPE_VIDEO_START: &str = "videoStart";
    pub const TYPE_VIDEO_STOP: &str = "videoStop";
    pub const TYPE_ALARM_GEOFENCE: &str = "alarmGeofence";
    pub const TYPE_ALARM_BATTERY: &str = "alarmBattery";
    pub const TYPE_ALARM_SOS: &str = "alarmSos";
    pub const TYPE_ALARM_REMOVE: &str = "alarmRemove";
    pub const TYPE_ALARM_CLOCK: &str = "alarmClock";
    pub const TYPE_ALARM_SPEED: &str = "alarmSpeed";
    pub const TYPE_ALARM_FALL: &str = "alarmFall";
    pub const TYPE_ALARM_VIBRATION: &str = "alarmVibration";
    pub const KEY_UNIQUE_ID: &str = "uniqueId";
    pub const KEY_FREQUENCY: &str = "frequency";
    pub const KEY_LANGUAGE: &str = "language";
    pub const KEY_TIMEZONE: &str = "timezone";
    pub const KEY_DEVICE_PASSWORD: &str = "devicePassword";
    pub const KEY_RADIUS: &str = "radius";
    pub const KEY_MESSAGE: &str = "message";
    pub const KEY_ENABLE: &str = "enable";
    pub const KEY_DATA: &str = "data";
    pub const KEY_DURATION: &str = "duration";
    pub const KEY_INDEX: &str = "index";
    pub const KEY_PHONE: &str = "phone";
    pub const KEY_SERVER: &str = "server";
    pub const KEY_PORT: &str = "port";
    pub const KEY_NO_QUEUE: &str = "noQueue";
}
