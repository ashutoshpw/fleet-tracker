// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import type { RequestContext } from '../context';
import { IllegalArgumentException, NullPointerException } from '../errors';
import type { Entity, Fields, Model } from '../model/define';
import { Device, Group, User } from '../model/index';
import { SERVICE_ACCOUNT_ID } from '../permissions';
import { empty, entities, entity, noContent } from '../reply';
import type { Route } from '../route';
import {
  type Condition, contains, equals, MAX_GROUP_DEPTH, merge, ownedBy, type Query,
} from '../storage/index';

type BaseFields = Fields & { id: Model['fields'][string] };

async function checkGroupHierarchy(context: RequestContext, group: Group, addition: boolean): Promise<void> {
  if (group.groupId <= 0) return;
  const groups = await context.storage.getObjects(Group, { columns: { include: ['id', 'groupId'] } });
  const parents = new Map(groups.map(({ id, groupId }) => [id, groupId]));
  parents.set(addition ? 0 : group.id, group.groupId);
  for (const first of parents.values()) {
    let parentId = first;
    let depth = 1;
    while (parentId > 0) {
      depth += 1;
      if (depth > MAX_GROUP_DEPTH) {
        throw new IllegalArgumentException('Maximum group depth exceeded');
      }
      parentId = parents.get(parentId) ?? 0;
    }
  }
}

export async function getSingle<F extends BaseFields>(context: RequestContext, model: Model<F>): Promise<Response> {
  const id = context.path.long('id');
  await context.permissions.checkPermission(model, context.userId, id);
  const object = await context.storage.getById(model, id);
  return object ? entity(model, object) : empty(404);
}

export async function addObject<F extends BaseFields>(context: RequestContext, model: Model<F>): Promise<Response> {
  const { userId, storage, audit } = context;
  const object = await context.body(model);
  await context.permissions.checkEdit(userId, model, object, true, false);
  if (model.name === 'Group') {
    await checkGroupHierarchy(context, object as unknown as Group, true);
  }

  const id = await storage.addObject(model, object);
  Object.assign(object, { id });
  await audit.create(userId, model, id);

  if (userId !== SERVICE_ACCOUNT_ID) {
    await storage.addLink({ owner: User, ownerId: userId, property: model, propertyId: id });
    await audit.link(userId, User, userId, model, id);
  }
  return entity(model, object);
}

export async function updateObject<F extends BaseFields>(
  context: RequestContext,
  model: Model<F>,
  /** Extra checks before the update; returns whether the readonly restriction is skipped. */
  prepare?: (object: Entity<F>) => Promise<boolean>,
): Promise<Response> {
  const { userId, storage } = context;
  const object = await context.optionalBody(model);
  if (!object) {
    throw new NullPointerException(`org.traccar.model.BaseModel.getId()`, 'entity');
  }
  const id = object.id as number;
  await context.permissions.checkPermission(model, userId, id);
  const skipReadonly = await prepare?.(object) ?? false;
  await context.permissions.checkEdit(userId, model, object, false, skipReadonly);
  if (model.name === 'Group') {
    await checkGroupHierarchy(context, object as unknown as Group, false);
  }

  await storage.updateObject(model, object, { condition: equals('id', id) });
  if (model.name === 'User') {
    const user = object as unknown as User;
    if (user.hashedPassword !== null) {
      await storage.updateObject(User, user, {
        columns: { include: ['hashedPassword', 'salt'] }, condition: equals('id', id),
      });
    }
  }
  await context.audit.edit(userId, model, id);
  return entity(model, object);
}

export async function removeObject(context: RequestContext, model: Model): Promise<Response> {
  const { userId } = context;
  const id = context.path.long('id');
  await context.permissions.checkPermission(model, userId, id);
  await context.permissions.checkEditModel(userId, model, false, false);
  await context.storage.removeObjects(model, equals('id', id));
  await context.audit.remove(userId, model, id);
  return noContent();
}

/** Conditions of the `all` and `userId` parameters. */
export async function visibleObjects(
  context: RequestContext, model: Model, excludeGroupsForUser: boolean,
): Promise<Condition[]> {
  const { userId, permissions, query } = context;
  const requested = query.long('userId');
  if (query.boolean('all')) {
    return await permissions.notAdmin(userId) ? [ownedBy(User, userId, model)] : [];
  }
  if (requested === 0) {
    return [ownedBy(User, userId, model)];
  }
  await permissions.checkUser(userId, requested);
  return [ownedBy(User, requested, model, { excludeGroups: excludeGroupsForUser })];
}

export function listQuery(
  context: RequestContext, conditions: Condition[], searchColumns: readonly string[], sortField: string,
): Query {
  const { query } = context;
  const keyword = query.string('keyword');
  return {
    columns: query.boolean('excludeAttributes') ? { exclude: ['attributes'] } : undefined,
    condition: merge(keyword ? [...conditions, contains(searchColumns, keyword)] : conditions),
    order: { column: sortField, limit: query.int('limit'), offset: query.int('offset') },
  };
}

interface ObjectOptions {
  /** Also filters by groupId and deviceId, for objects that link to devices and groups. */
  extended?: boolean;
  sortField: string;
  searchColumns: readonly string[];
}

async function listObjects<F extends BaseFields>(
  context: RequestContext, model: Model<F>, { extended = false, sortField, searchColumns }: ObjectOptions,
): Promise<Response> {
  const { userId, permissions, query } = context;
  const conditions = await visibleObjects(context, model, extended);
  if (extended) {
    for (const [name, owner] of [['groupId', Group], ['deviceId', Device]] as const) {
      const id = query.long(name);
      if (id > 0) {
        await permissions.checkPermission(owner, userId, id);
        conditions.push(ownedBy(owner, id, model, { excludeGroups: true }));
      }
    }
  }
  const objects = await context.storage.getObjects(model, listQuery(context, conditions, searchColumns, sortField));
  return entities(model, objects);
}

/** The routes that all kinds of objects have: list, read, add, update and remove. */
export function objectRoutes<F extends BaseFields>(path: string, model: Model<F>, options: ObjectOptions): Route[] {
  return [
    { method: 'GET', path, handle: (context) => listObjects(context, model, options) },
    { method: 'POST', path, handle: (context) => addObject(context, model) },
    ...singleRoutes(path, model),
  ];
}

export function singleRoutes<F extends BaseFields>(path: string, model: Model<F>): Route[] {
  return [
    { method: 'GET', path: `${path}/:id`, handle: (context) => getSingle(context, model) },
    { method: 'PUT', path: `${path}/:id`, handle: (context) => updateObject(context, model) },
    { method: 'DELETE', path: `${path}/:id`, handle: (context) => removeObject(context, model) },
  ];
}
