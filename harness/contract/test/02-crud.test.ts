import { describe, expect, test } from "bun:test";
import { runId } from "../src/config";
import { expectContract, expectOk, getAdmin } from "../src/session";

interface Resource {
  path: string;
  component: string;
  snapshot: string;
  create: () => Record<string, unknown>;
  update: (item: Record<string, unknown>) => Record<string, unknown>;
  /** The field the update changes, checked to really change. */
  changed: string;
  /** Whether GET /path/{id} exists in the spec. */
  getOne?: boolean;
}

const ics = Buffer.from(
  [
    "BEGIN:VCALENDAR",
    "VERSION:2.0",
    "PRODID:-//Fleet//Contract//EN",
    "BEGIN:VEVENT",
    "UID:fleet-contract@example.test",
    "DTSTART:20260101T080000Z",
    "DTEND:20260101T170000Z",
    "RRULE:FREQ=DAILY",
    "SUMMARY:Work hours",
    "END:VEVENT",
    "END:VCALENDAR",
  ].join("\r\n"),
).toString("base64");

const resources: Resource[] = [
  {
    path: "/devices",
    component: "Device",
    snapshot: "device",
    create: () => ({ name: `${runId} device`, uniqueId: `${runId}-crud`, phone: "+10000000000", category: "car" }),
    update: (d) => ({ ...d, name: `${runId} device renamed`, model: "test" }),
    changed: "name",
    getOne: true,
  },
  {
    path: "/groups",
    component: "Group",
    snapshot: "group",
    create: () => ({ name: `${runId} group` }),
    update: (g) => ({ ...g, name: `${runId} group renamed` }),
    changed: "name",
    getOne: true,
  },
  {
    path: "/geofences",
    component: "Geofence",
    snapshot: "geofence",
    create: () => ({ name: `${runId} geofence`, area: "CIRCLE (28.6139 77.209, 500)" }),
    update: (g) => ({ ...g, description: "updated" }),
    changed: "description",
    getOne: true,
  },
  {
    path: "/notifications",
    component: "Notification",
    snapshot: "notification",
    create: () => ({ type: "deviceOnline", notificators: "web", always: false }),
    update: (n) => ({ ...n, always: true }),
    changed: "always",
    getOne: true,
  },
  {
    path: "/drivers",
    component: "Driver",
    snapshot: "driver",
    create: () => ({ name: `${runId} driver`, uniqueId: `${runId}-driver` }),
    update: (d) => ({ ...d, name: `${runId} driver renamed` }),
    changed: "name",
    getOne: true,
  },
  {
    path: "/maintenance",
    component: "Maintenance",
    snapshot: "maintenance",
    create: () => ({ name: `${runId} oil change`, type: "totalDistance", start: 0, period: 10000000 }),
    update: (m) => ({ ...m, period: 5000000 }),
    changed: "period",
    getOne: true,
  },
  {
    path: "/calendars",
    component: "Calendar",
    snapshot: "calendar",
    create: () => ({ name: `${runId} calendar`, data: ics }),
    update: (c) => ({ ...c, name: `${runId} calendar renamed` }),
    changed: "name",
    getOne: true,
  },
  {
    path: "/attributes/computed",
    component: "Attribute",
    snapshot: "computed-attribute",
    create: () => ({ description: `${runId} speed in km/h`, attribute: "speedKmh", expression: "speed * 1.852", type: "number" }),
    update: (a) => ({ ...a, expression: "speed * 1.852 + 0" }),
    changed: "expression",
    getOne: true,
  },
  {
    path: "/commands",
    component: "Command",
    snapshot: "saved-command",
    create: () => ({ description: `${runId} custom`, type: "custom", attributes: { data: "ping" } }),
    update: (c) => ({ ...c, description: `${runId} custom renamed` }),
    changed: "description",
    getOne: true,
  },
  {
    path: "/points",
    component: "Point",
    snapshot: "point",
    create: () => ({ name: `${runId} depot`, latitude: 28.6139, longitude: 77.209 }),
    update: (p) => ({ ...p, description: "main depot" }),
    changed: "description",
    getOne: true,
  },
  {
    path: "/orders",
    component: "Order",
    snapshot: "order",
    create: () => ({ uniqueId: `${runId}-order`, description: "delivery", fromAddress: "A", toAddress: "B" }),
    update: (o) => ({ ...o, description: "delivery, updated" }),
    changed: "description",
    getOne: true,
  },
];

describe("create, read, update and delete", () => {
  for (const r of resources) {
    test(r.path, async () => {
      const { client } = await getAdmin();

      const created = await client.post(r.path, { json: r.create() });
      expectOk(created);
      expectContract(`${r.snapshot}`, created.json, r.component, created);
      const item = created.json as Record<string, unknown>;
      const id = item.id as number;
      expect(id).toBeGreaterThan(0);
      let deleted = false;
      try {
        const list = await client.get(r.path);
        expectOk(list);
        expect((list.json as { id: number }[]).some((x) => x.id === id)).toBe(true);

        if (r.getOne) {
          const one = await client.get(`${r.path}/${id}`);
          expectOk(one);
          expect(one.json).toEqual(item);
        }

        const body = r.update(item);
        const updated = await client.put(`${r.path}/${id}`, { json: body });
        expectOk(updated);
        expectContract(`${r.snapshot}-updated`, updated.json, r.component, updated);
        const after = updated.json as Record<string, unknown>;
        expect(after[r.changed]).toEqual(body[r.changed]);
        expect(after[r.changed]).not.toEqual(item[r.changed]);

        if (r.getOne) {
          // The update is stored, not just echoed back.
          const stored = await client.get(`${r.path}/${id}`);
          expectOk(stored);
          expect(stored.json).toEqual(after);
        }

        const removed = await client.delete(`${r.path}/${id}`);
        expect(removed.status).toBe(204);
        deleted = true;

        const gone = await client.get(r.path);
        expect((gone.json as { id: number }[]).some((x) => x.id === id)).toBe(false);
      } finally {
        if (!deleted) await client.delete(`${r.path}/${id}`);
      }
    });
  }

  test("/users", async () => {
    const { client } = await getAdmin();
    const created = await client.post("/users", {
      json: { name: `${runId} user`, email: `${runId}-user@example.test`, password: crypto.randomUUID() },
    });
    expectOk(created);
    expectContract("user", created.json, "User", created);
    const user = created.json as Record<string, unknown>;
    try {
      const one = await client.get(`/users/${user.id}`);
      expectOk(one);
      expect(one.json).toEqual(user);

      const updated = await client.put(`/users/${user.id}`, { json: { ...user, name: `${runId} user renamed` } });
      expectOk(updated);
      expect((updated.json as { name: string }).name).toBe(`${runId} user renamed`);

      const stored = await client.get(`/users/${user.id}`);
      expectOk(stored);
      expect(stored.json).toEqual(updated.json);
    } finally {
      expect((await client.delete(`/users/${user.id}`)).status).toBe(204);
    }
  });

  test("a duplicate device identifier is refused", async () => {
    const { client } = await getAdmin();
    const body = { name: `${runId} dup`, uniqueId: `${runId}-dup` };
    const first = await client.post("/devices", { json: body });
    expectOk(first);
    try {
      const second = await client.post("/devices", { json: body });
      expect(second.status).toBe(400);
    } finally {
      await client.delete(`/devices/${(first.json as { id: number }).id}`);
    }
  });
});
