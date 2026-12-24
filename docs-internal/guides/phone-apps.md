---
type: Guide
title: Phone apps
description: How the Kotlin and Expo tracker apps report locations, buffer offline and get built.
tags: [android, expo, osmand]
status: draft
---

# Two tracker apps

Both apps turn an Android phone into a tracker. They have the same settings: server address, device ID, interval (default 30 seconds), distance filter and accuracy. Each keeps readings in an on-phone SQLite queue, capped at 10,000, and sends them oldest first when the network is back.

| | Kotlin app | Expo app |
| --- | --- | --- |
| Folder | `apps/android` | `apps/mobile` |
| Package | `app.w3dev.fleet` | `app.w3dev.fleet.expo` |
| Location source | Android `LocationManager`, no Google Play services needed | `expo-location` background task |
| Background | Foreground service of type `location` | Expo's foreground service option |
| Tests | JUnit, `./gradlew testDebugUnitTest` | `bun test src` |

The two package IDs differ, so both apps can be installed on one phone and compared for battery use and reliability.

## The OsmAnd request

Each reading is one `POST` to the server address with the fields in the query string and an empty body:

```text
POST https://fleet-osmand.example.com/?id=1234567890&timestamp=1766582400&lat=28.6139&lon=77.209&speed=19.43844&bearing=90&altitude=216.5&accuracy=4.5&batt=81&charge=false
```

- `speed` is in knots (metres per second times 1.943844) and `timestamp` in Unix seconds, as Traccar's OsmAnd decoder expects.
- Fields the phone doesn't know are left out.
- `200` means stored. `400` means the server doesn't know the device ID: the reading stays queued and the app says so.
- The smoke test in `deploy/traccar` sends exactly this request to stock Traccar 6.18.1 and reads it back.

## Using a phone with stock Traccar

1. In Traccar's web UI, add a device whose identifier is the app's device ID.
2. In the app, set the server address to the OsmAnd endpoint, for example the tunnel hostname that points at port 5055.
3. Start tracking, then allow "all the time" location so tracking survives the screen turning off and a reboot.

## Known limits

- Icons are placeholders until Fleet has brand assets.
- The Expo app is signed with the Expo template's public debug key. Fine for sideloading, not for Play.
- After a reboot, the Kotlin app restarts tracking only if "all the time" location is allowed. The Expo app's behaviour after a reboot is not verified.
