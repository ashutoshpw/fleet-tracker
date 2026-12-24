# Fleet for Android (Kotlin)

The default Fleet tracker app. It reports the phone's location to a Traccar-compatible server in the OsmAnd format, from a foreground service, and keeps readings on the phone while offline.

- Settings: server address, device ID, interval (default 30 s), distance filter, accuracy.
- Install: download `fleet-android-*.apk` from the latest GitHub release on the phone.
- Build: `./gradlew testDebugUnitTest assembleRelease` with JDK 17 and the Android SDK (API 36).

See `docs-internal/guides/phone-apps.md` for the request format and how CI signs the APK.
