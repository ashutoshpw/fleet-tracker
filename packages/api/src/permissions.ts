// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2022 - 2025 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import { NullPointerException, SecurityException } from './errors';
import type { Entity, Fields, Model } from './model/define';
import { Calendar, Command, create, Device, Group, ManagedUser, Server, User } from './model/index';
import { and, equals, ownedBy, type Storage } from './storage/index';

export const SERVICE_ACCOUNT_ID = 9_000_000_000_000_000_000;

export function serviceAccount(): User {
  return create(User, {
    id: SERVICE_ACCOUNT_ID, name: 'Service Account', email: 'none', administrator: true,
    attributes: { termsAccepted: true },
  });
}

export type Restriction = 'readonly' | 'deviceReadonly' | 'limitCommands' | 'disableReports' | 'fixedEmail';

/** What the current user may do. One instance per request; it remembers the server and the user. */
export class PermissionsService {
  private server?: Server;
  private user?: User;

  constructor(private readonly storage: Storage) {}

  async getServer(): Promise<Server> {
    this.server ??= (await this.storage.getObject(Server, { order: { column: 'id' } })) ?? undefined;
    if (!this.server) {
      throw new Error('The tenant has no server row');
    }
    return this.server;
  }

  /**
   * The user of this request. Like in Traccar, the first user that is asked for is kept, whatever
   * id later calls pass.
   */
  async getUser(userId: number): Promise<User | null> {
    if (!this.user && userId > 0) {
      this.user = userId === SERVICE_ACCOUNT_ID
        ? serviceAccount()
        : (await this.storage.getById(User, userId)) ?? undefined;
    }
    return this.user ?? null;
  }

  /** Forgets the cached user and server, for a request that signs in as someone else. */
  reset(user?: User): void {
    this.user = user;
    this.server = undefined;
  }

  private async requireUser(userId: number): Promise<User> {
    const user = await this.getUser(userId);
    if (!user) {
      throw new NullPointerException(
        'org.traccar.model.User.getAdministrator()', 'org.traccar.api.security.PermissionsService.getUser(long)', true,
      );
    }
    return user;
  }

  async notAdmin(userId: number): Promise<boolean> {
    return !(await this.requireUser(userId)).administrator;
  }

  async checkAdmin(userId: number): Promise<void> {
    if (await this.notAdmin(userId)) {
      throw new SecurityException('Administrator access required');
    }
  }

  async checkManager(userId: number): Promise<void> {
    const user = await this.requireUser(userId);
    if (!user.administrator && user.userLimit === 0) {
      throw new SecurityException('Manager access required');
    }
  }

  async checkRestriction(userId: number, restriction: Restriction): Promise<void> {
    const user = await this.requireUser(userId);
    if (!user.administrator && ((await this.getServer())[restriction] || user[restriction])) {
      throw new SecurityException('Operation restricted');
    }
  }

  /** Whether the user may write objects of a kind. */
  async checkEditModel(userId: number, model: Model, addition: boolean, skipReadonly: boolean): Promise<void> {
    const user = await this.requireUser(userId);
    if (user.administrator) return;

    const server = await this.getServer();
    let denied = false;
    if (!skipReadonly && (server.readonly || user.readonly)) {
      denied = true;
    } else if (model.name === 'Device') {
      denied = server.deviceReadonly || user.deviceReadonly || (addition && user.deviceLimit === 0);
      if (!denied && addition && user.deviceLimit > 0) {
        const devices = await this.storage.getObjects(Device, {
          columns: { include: ['id'] }, condition: ownedBy(User, userId, Device),
        });
        denied = devices.length >= user.deviceLimit;
      }
    } else if (model.name === 'Command') {
      denied = server.limitCommands || user.limitCommands;
    }
    if (denied) {
      throw new SecurityException('Write access denied');
    }
  }

  /** Whether the user may write this object, including the objects that it refers to. */
  async checkEdit<F extends Fields>(
    userId: number, model: Model<F>, object: Entity<F>, addition: boolean, skipReadonly: boolean,
  ): Promise<void> {
    if (!(await this.notAdmin(userId))) return;
    await this.checkEditModel(userId, model, addition, skipReadonly);

    const after = object as unknown as Record<string, number>;
    const references: [string, Model][] = [['groupId', Group], ['calendarId', Calendar]];
    if (model.name === 'Notification') {
      references.push(['commandId', Command]);
    }
    for (const [field, target] of references) {
      if (!(field in model.fields) || !(after[field]! > 0)) continue;
      const before = addition ? null : await this.storage.getObject(model as Model, {
        columns: { include: [field] }, condition: equals('id', after.id!),
      });
      if (!before || before[field] !== after[field]) {
        await this.checkPermission(target, userId, after[field]!);
      }
    }
  }

  async checkUser(userId: number, managedUserId: number): Promise<void> {
    if (userId === managedUserId || !(await this.notAdmin(userId))) return;
    const user = await this.requireUser(userId);
    if (user.userLimit === 0 || (await this.storage.getLinks({
      owner: User, ownerId: userId, property: ManagedUser, propertyId: managedUserId,
    })).length === 0) {
      throw new SecurityException('User access denied');
    }
  }

  /**
   * The first tenant has the people who look after all tenants. Its other administrators must not take over
   * such an account, for example with a new password.
   */
  async checkPlatformAdmin(userId: number, target: User): Promise<void> {
    if (target.platformAdmin && target.id !== userId && !(await this.requireUser(userId)).platformAdmin) {
      throw new SecurityException('Platform administrator access required');
    }
  }

  async checkUserUpdate(userId: number, before: User, after: User): Promise<void> {
    if (before.administrator !== after.administrator || before.deviceLimit !== after.deviceLimit
        || before.userLimit !== after.userLimit || before.login !== after.login) {
      await this.checkAdmin(userId);
    }
    const user = userId > 0 ? await this.getUser(userId) : null;
    const time = (date: Date | null) => date?.getTime() ?? null;
    if (user?.expirationTime
        && (before.id === 0 || time(before.expirationTime) !== time(after.expirationTime))
        && (!after.expirationTime || user.expirationTime.getTime() < after.expirationTime.getTime())) {
      await this.checkAdmin(userId);
    }
    if (before.readonly !== after.readonly || before.deviceReadonly !== after.deviceReadonly
        || before.disabled !== after.disabled || before.limitCommands !== after.limitCommands
        || before.disableReports !== after.disableReports || before.fixedEmail !== after.fixedEmail) {
      if (userId === after.id) {
        await this.checkAdmin(userId);
      } else if (after.id > 0) {
        await this.checkUser(userId, after.id);
      } else {
        await this.checkManager(userId);
      }
    }
    if (before.fixedEmail && before.email !== after.email) {
      await this.checkAdmin(userId);
    }
  }

  /**
   * Whether the user may ask the Fleet server about a device. The server knows the devices of all tenants, and
   * checkPermission() believes whatever id an administrator gives.
   */
  async checkServerDevice(userId: number, deviceId: number): Promise<void> {
    await this.checkPermission(Device, userId, deviceId);
    if (!(await this.storage.getById(Device, deviceId))) {
      throw new SecurityException('Device access denied');
    }
  }

  /** Whether the user can see an object, directly or through groups. */
  async checkPermission(model: Model, userId: number, objectId: number): Promise<void> {
    const target = model.name === 'LinkedDevice' ? Device : model;
    if (!(await this.notAdmin(userId)) || (target.name === 'User' && userId === objectId)) return;
    const property = target.name === 'User' ? ManagedUser : target;
    const object = await this.storage.getObject(target as Model, {
      columns: { include: ['id'] },
      condition: and(equals('id', objectId), ownedBy(User, userId, property)),
    });
    if (!object) {
      throw new SecurityException(`${target.name} access denied`);
    }
  }
}
