// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 - 2026 Anton Tananaev (anton@traccar.org),
// Copyright 2017 Andrey Kunitsyn (andrey@traccar.org), Apache License 2.0. Modified: rewritten in TypeScript.
import { Keys } from './config/index';
import type { RequestContext } from './context';
import { NullPointerException, RuntimeException, UnavailableException } from './errors';
import { copyAttributes, getBoolean, getString } from './json/attributes';
import { Command, create, Device, QueuedCommand } from './model/index';

export const COMMAND_TYPES = [
  'custom', 'deviceIdentification', 'positionSingle', 'positionPeriodic', 'positionStop', 'engineStop', 'engineResume',
  'alarmArm', 'alarmDisarm', 'alarmDismiss', 'setTimezone', 'requestPhoto', 'powerOff', 'rebootDevice', 'factoryReset',
  'sendSms', 'sendUssd', 'sosNumber', 'silenceTime', 'setPhonebook', 'message', 'voiceMessage', 'outputControl',
  'voiceMonitoring', 'setAgps', 'setIndicator', 'configuration', 'getVersion', 'firmwareUpdate', 'setConnection',
  'setOdometer', 'getModemStatus', 'getDeviceStatus', 'setSpeedLimit', 'modePowerSaving', 'modeDeepSleep', 'videoStart',
  'videoStop', 'alarmGeofence', 'alarmBattery', 'alarmSos', 'alarmRemove', 'alarmClock', 'alarmSpeed', 'alarmFall',
  'alarmVibration',
] as const;

/** Whether text messages are set up, on this side and on the Fleet server, which sends them. */
export const smsEnabled = ({ config }: Pick<RequestContext, 'config'>): boolean =>
  config.has(Keys.SMS_HTTP_URL) || config.has(Keys.SMS_AWS_REGION);

export function copyCommand(command: Command, deviceId: number): Command {
  return create(Command, {
    deviceId, type: command.type, textChannel: command.textChannel, description: '',
    attributes: copyAttributes(command.attributes),
  });
}

/** What Traccar does for a device that is not connected, for when there is no Fleet server to ask. */
async function queueCommand({ storage }: RequestContext, command: Command): Promise<QueuedCommand> {
  if (getBoolean(command.attributes, 'noQueue')) {
    throw new RuntimeException('Failed to send command');
  }
  const queued = create(QueuedCommand, {
    deviceId: command.deviceId, type: command.type, textChannel: command.textChannel,
    attributes: copyAttributes(command.attributes),
  });
  queued.id = await storage.addObject(QueuedCommand, queued);
  return queued;
}

/** Sends a command, or stores it until the device connects. Returns the stored command in that case. */
export async function sendCommand(context: RequestContext, command: Command): Promise<QueuedCommand | null> {
  const { storage, server } = context;
  const device = await storage.getById(Device, command.deviceId);
  if (!device) {
    throw new NullPointerException('org.traccar.model.Device.getPositionId()', 'device');
  }
  const data = getString(command.attributes, 'data');
  if (data?.includes('{uniqueId}')) {
    command.attributes.data = data.replaceAll('{uniqueId}', device.uniqueId ?? '');
  }
  if (command.textChannel && !smsEnabled(context)) {
    throw new RuntimeException('SMS not configured');
  }
  if (server.configured) {
    return server.sendCommand(command);
  }
  if (command.textChannel) {
    throw new UnavailableException('Text messages need the Fleet server (FLEET_SERVER_URL)');
  }
  return queueCommand(context, command);
}
