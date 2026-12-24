# Fleet Expo (Android GPS tracker)

Turns an Android phone into a GPS tracker for Fleet. It reports to any Traccar-compatible
server with the OsmAnd protocol over HTTP: one `POST` per point to the server URL, with
`id`, `lat`, `lon`, `timestamp`, `speed` (knots), `bearing`, `altitude`, `accuracy`, `batt`
and `charge` in the query string.

This is the Expo (React Native) client, package `app.w3dev.fleet.expo`. The default client is
the Kotlin app (`app.w3dev.fleet`); both can be installed side by side.

## Settings

| Setting | Default | Notes |
| --- | --- | --- |
| Server URL | empty | Full URL, e.g. `https://track.example.com/`. A bare `host:5055` becomes `http://host:5055/`. |
| Device ID | random 10 digits | Generated once. Register the same ID on the server. |
| Interval | 30 s | At most one point per interval is recorded (minimum 5 s). |
| Distance | 0 m | Minimum movement between updates; 0 turns it off. |
| Accuracy | high | high, balanced or low (GPS vs. network, battery use). |

Tracking runs as an Android foreground service with the notification
"Fleet is tracking your location". Every fix goes into an on-device SQLite queue first and is
sent oldest first. If the server is unreachable the points stay queued (up to 10,000; the oldest
are dropped beyond that) and are retried on the next fix, and every 30 s while the app is open.
If the server answers HTTP 400 the device ID is not registered there: points stay queued and the
screen shows the error until the ID is added on the server.

## Install the APK

1. On the phone, open the repository's GitHub **Releases** page (or the latest successful
   Android workflow run under **Actions**) and download the `fleet-expo` APK.
2. Open the file and allow installing from this source when Android asks.
3. Open Fleet Expo, enter the server URL, note the device ID and add it on the server, then tap
   **Start tracking**. Allow location ("Allow all the time" if offered) and notifications.
4. For steady tracking, set the app's battery usage to "Unrestricted" in Android settings.

The release APK is signed with the Expo template's debug keystore, so it is for sideloading,
not the Play Store.

## Develop

Bun only (`bun.lock`); do not use npm or yarn here.

```sh
bun install
bun run typecheck
bun run lint
bun run test          # pure protocol, queue and settings logic, no device needed
bun run prebuild      # generates ./android (not committed; continuous native generation)
bun run android       # build and run on a connected device or emulator (needs Android SDK)
bun run start         # Metro for an installed development build
```

Expo Go cannot run background location with a foreground service; use a build from
`bun run android` or the CI APK.

Layout: `src/protocol` (OsmAnd parameters), `src/queue` (offline buffer), `src/settings`,
`src/tracking` (background task, permissions, status), `src/App.tsx` (the one screen).

Known limit: after a reboot or a force stop, tracking may not come back by itself; open the app
and check the status line, and tap Start again if it says off.
