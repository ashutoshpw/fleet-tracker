# Working on Fleet web

Fleet web rebuilds traccar-web in Next.js. It talks to the Traccar API, so it also runs against a stock Traccar server.

```sh
FLEET_API_PROXY=http://localhost:8082 bun run dev --port 3100
node scripts/seed-demo.mjs        # demo devices, once
bun run typecheck && bun run lint && bun run test
bun run test:integration          # needs the dev server from above
bun run test:e2e                  # Playwright, needs Chromium
```

## Where things are

| Path                                          | What is there                                                                                                                                         |
| --------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| `app/`                                        | Routes only. Each `page.tsx` re-exports a screen. `(auth)` works without a session, `(app)` needs one.                                                |
| `features/`                                   | One file per screen: `settings/`, `reports/`, `login/`, `main/`                                                                                       |
| `components/ui/`                              | shadcn/ui on Radix. Use these before you build something new.                                                                                         |
| `components/common/`                          | Fields, page layout, menus, dialogs, values of a position                                                                                             |
| `components/settings/`, `components/reports/` | Building blocks of those two kinds of pages                                                                                                           |
| `components/map/`                             | The map, its layers and controls                                                                                                                      |
| `components/app/`                             | Providers, sign-in guard, live socket, theme                                                                                                          |
| `lib/api.ts`, `lib/types.ts`                  | API client and a type for every model                                                                                                                 |
| `lib/attributes/`                             | Known attributes with names, types and units                                                                                                          |
| `lib/util/`                                   | Formatters, unit converters, exports                                                                                                                  |
| `lib/i18n/`                                   | Languages. `l10n/*.json` have Traccar's keys and Fleet's own, which start with `fleet`. New texts go in `fleet-strings.ts` until they are translated. |
| `store/`                                      | Zustand stores: session, devices, events, geofences, groups and so on                                                                                 |

## Rules

- Everything runs in the browser only, so a component may read `window` while it renders.
- Paths for the API client have no `/api/` in front: `api.list('groups')`, `endpoint="calendars"`.
- Load data in `useAsyncTask` and pass on its `signal`. Wrap handlers in `useCatch`. Both show errors to the user.
- Fields call `onChange` with the value, not with an event.
- Every text goes through `t()`. Icons come from `lucide-react`. An icon button is an `IconButton`, which needs a label.
- Colours come from the tokens in `app/globals.css`. Green, amber and red are only for states.
- Use `ps-`, `pe-`, `start-`, `end-` and not left or right, because Arabic, Hebrew and Persian are written from right to left.
- A default for `usePersistedState` that is a list or object belongs outside the component.
- Start a ported file with the line about Traccar that the other files have.

## Add a settings page

`features/settings/GroupPage.tsx` and `GroupsPage.tsx` are the examples.

1. The list: call `useCollection('drivers')`. It searches, loads more on scroll and reloads. Draw `PageLayout`, `SearchHeader` and `CollectionTable` with its columns, and `CollectionActions` as `actions`. Switches and buttons for the list are children of `SearchHeader`.
2. The form: keep the item in `useState<Draft<Driver>>()` and give it to `EditItemView`. It loads, saves and goes back. Put fields in `FormSection`, and add `EditAttributesAccordion` when the model has attributes.
3. In `onItemSaved`, refresh the store if there is one, so that other pages see the change.
4. Add the routes `app/(app)/settings/drivers/page.tsx`, `settings/driver/page.tsx` and `settings/driver/[id]/page.tsx`. Each one is a line like `export { default } from '@/features/settings/DriverPage';`.

A page that sends something instead of editing an item, such as `CommandDevicePage.tsx`, uses `FormPage`. `ConnectionsView` lists everything that can be linked to a device, group or user.

New items start with empty attributes. Pass a `defaultItem` when a model has none, because the server refuses fields that it does not know. Set an attribute to `undefined` to remove it.

Choosing one item: `SelectField`, with `endpoint` or `data`. A short fixed list: `OptionField`. Links between objects: `LinkField`, which saves each change at once.

## Add a report page

`features/reports/TripReportPage.tsx` is the example.

1. Draw `ReportLayout` with a `ReportFilter`. The filter keeps devices and period in the address and calls `onShow` with them.
2. Wrap `onShow` in `useCatchCallback`. When something else changes the result, such as a "daily" switch, list it as a dependency and the report loads again. A filter of your own goes into the address with `replaceParam`.
3. Load with `api.report<Item>('stops', query)`. Without its header the server answers with a spreadsheet.
4. Let the user choose columns with `ColumnSelect` and keep them with `usePersistedState`. Use traccar-web's key, such as `stopColumns`.
5. Draw the rows with `ReportTable`. It draws more of them while the user scrolls and all of them for the printer, so pass it a list that only changes with the data. `MapToggle` goes in front of a row that has a place.
6. Give `ReportLayout` a `map` only while a row is selected.
7. Export with `toSheets` and `useReportExport`, and schedule with `useReportSchedule`.
8. Add `app/(app)/reports/stops/page.tsx`.

For numbers over time there is `components/reports/chart/LineChart.tsx`.

Pages that nobody has made yet are caught by `app/(app)/[...path]`. A route of its own takes over by itself.

## Map

Put layers and controls inside `MapView`. They appear once the base map has loaded. A new layer uses `useMapLayer`. A new button uses `useMapControl` and `createPortal`, like `MapSwitcher`. Give layers `metadata: layerTitle(...)` if the user should be able to hide them.

There is one map for the whole app, so show only one `MapView` at a time.

- `components/map/main/` has the layers and cameras of the live map, `overlay/` the overlays such as traffic, `draw/` what edits geofences and points.
- `MapListLayout` is a map with a list next to it. `StatusCard` shows a device over a map, in a container that is `relative`.
- Children of `MapView` start again when the user picks another base map. State that must survive that belongs above `MapView`, see `MainMap`.

## Installing and updates

`app/manifest.ts` and `public/service-worker.js` make the app installable. The worker keeps the files of the build and an offline page, and never anything from the API. `/sw.js` has another version in it after each build, which is how `UpdateController` finds out that there is an update. It only runs in production builds.

## Tests

`tests/unit` runs offline. `renderScreen` and `fakeApi` in `tests/support` render a screen with made-up answers. `installFakeMap` and `renderOnMap` in `tests/support/fake-map.tsx` stand in for the map, which needs WebGL. Their `check()` runs MapLibre's own validation on every layer. Add your page to a file in `tests/e2e`.
