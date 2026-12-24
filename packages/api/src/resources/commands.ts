// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2026 Anton Tananaev (anton@traccar.org),
// Copyright 2016 Gabor Somogyi (gabor.g.somogyi@gmail.com), Copyright 2017 Andrey Kunitsyn (andrey@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import { COMMAND_TYPES, copyCommand, sendCommand } from '../commands';
import type { RequestContext } from '../context';
import { NullPointerException, SilentException } from '../errors';
import { Attribute, Command, Device, Group, QueuedCommand, User } from '../model/index';
import { entities, entity, json, jsonText, noContent } from '../reply';
import { writeValue } from '../json/writer';
import type { Route } from '../route';
import { and, ownedBy } from '../storage/index';
import { getAccessibleDevices } from '../devices';
import { addObject, objectRoutes, removeObject, updateObject } from './objects';

const typed = (types: readonly string[]) => json(types.map((type) => ({ type })));

/** Saved commands of a device that its protocol understands. */
async function listSendable(context: RequestContext): Promise<Response> {
  const { userId, storage, permissions, server, query } = context;
  const deviceId = query.long('deviceId');
  await permissions.checkPermission(Device, userId, deviceId);
  const position = await storage.getLatestPosition(deviceId);
  const commands = await storage.getObjects(Command, {
    condition: and(ownedBy(User, userId, Command), ownedBy(Device, deviceId, Command)),
    order: { column: 'description' },
  });
  if (commands.length === 0) return entities(Command, []);
  const protocol = position
    ? (await server.protocols()).find(({ name }) => name === position.protocol) : undefined;
  return entities(Command, commands.filter(({ type, textChannel }) => (protocol
    ? (textChannel ? protocol.textCommands : protocol.dataCommands).includes(type ?? '')
    : type === 'custom')));
}

async function send(context: RequestContext): Promise<Response> {
  const { userId, storage, permissions, audit, query } = context;
  const groupId = query.long('groupId');
  let command = await context.optionalBody(Command);
  if (!command) {
    throw new NullPointerException('org.traccar.model.Command.getId()', 'entity');
  }
  if (command.id > 0) {
    await permissions.checkPermission(Command, userId, command.id);
    const { deviceId } = command;
    command = await storage.getById(Command, command.id);
    if (!command) {
      throw new NullPointerException('org.traccar.model.Command.setDeviceId(long)', 'entity');
    }
    command.deviceId = deviceId;
  } else {
    await permissions.checkRestriction(userId, 'limitCommands');
  }

  if (groupId > 0) {
    await permissions.checkPermission(Group, userId, groupId);
    const queued: QueuedCommand[] = [];
    for (const device of await getAccessibleDevices(storage, userId, [], [groupId])) {
      const stored = await sendCommand(context, copyCommand(command, device.id));
      if (stored) queued.push(stored);
    }
    if (queued.length > 0) return entities(QueuedCommand, queued, 202);
  } else {
    await permissions.checkPermission(Device, userId, command.deviceId);
    const stored = await sendCommand(context, command);
    if (stored) return entity(QueuedCommand, stored, 202);
  }

  await audit.command(userId, groupId, command.deviceId);
  return entity(Command, command);
}

async function listTypes(context: RequestContext): Promise<Response> {
  const { userId, storage, permissions, server, query } = context;
  const deviceId = query.long('deviceId');
  const textChannel = query.boolean('textChannel');
  if (deviceId === 0) return typed(COMMAND_TYPES);
  await permissions.checkPermission(Device, userId, deviceId);
  if (!server.configured && !(await storage.getLatestPosition(deviceId))) {
    return typed(['custom']);
  }
  await permissions.checkServerDevice(userId, deviceId);
  return typed(await server.commandTypes(deviceId, textChannel));
}

async function testAttribute(context: RequestContext): Promise<Response> {
  const { userId, storage, permissions, server, query } = context;
  const deviceId = query.long('deviceId');
  const attribute = await context.optionalBody(Attribute);
  await permissions.checkAdmin(userId);
  await permissions.checkPermission(Device, userId, deviceId);
  if (!(await storage.getLatestPosition(deviceId))) {
    throw new NullPointerException('org.traccar.model.Position.getDeviceId()', 'position');
  }
  if (!attribute) {
    throw new SilentException('java.lang.NullPointerException');
  }
  const result = await server.testAttribute(deviceId, attribute);
  if (result === null) return noContent();
  // A text is sent as it is, without quotes.
  return jsonText(result.startsWith('"') ? JSON.parse(result) as string : result);
}

/** Wraps a change of computed attributes, which only administrators may make. */
const adminOnly = (action: (context: RequestContext) => Promise<Response>) => async (context: RequestContext) => {
  await context.permissions.checkAdmin(context.userId);
  return action(context);
};

const COMPUTED = '/attributes/computed';

export const commandRoutes: Route[] = [
  { method: 'GET', path: '/commands/send', handle: listSendable },
  { method: 'POST', path: '/commands/send', handle: send },
  { method: 'GET', path: '/commands/types', handle: listTypes },
  ...objectRoutes('/commands', Command, {
    extended: true, sortField: 'description', searchColumns: ['description'],
  }),
  { method: 'POST', path: `${COMPUTED}/test`, handle: testAttribute },
  { method: 'POST', path: COMPUTED, handle: adminOnly((context) => addObject(context, Attribute)) },
  { method: 'PUT', path: `${COMPUTED}/:id`, handle: adminOnly((context) => updateObject(context, Attribute)) },
  { method: 'DELETE', path: `${COMPUTED}/:id`, handle: adminOnly((context) => removeObject(context, Attribute)) },
  ...objectRoutes(COMPUTED, Attribute, { extended: true, sortField: 'description', searchColumns: ['description'] })
    .filter(({ method }) => method === 'GET'),
];
