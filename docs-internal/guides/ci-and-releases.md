---
type: Guide
title: CI and releases
description: What GitHub Actions runs on pull requests and on main, and the optional signing secrets.
tags: [ci, github-actions, signing]
status: draft
---

# Workflows

| Workflow | When | What it does |
| --- | --- | --- |
| `ci.yml` | Every pull request | Builds and tests both APKs, runs stock Traccar with the smoke test, validates these docs. |
| `release.yml` | Every push to `main` | Builds both APKs and creates a GitHub release `v0.1.N` with them attached. |
| `build-apks.yml` | Called by the two above | The shared Kotlin and Expo build jobs. |

Pull request builds upload the APKs as workflow artifacts named `fleet-android-apk` and `fleet-expo-apk`.

## Signing

Without secrets, the Kotlin APK is signed with a debug key that the workflow keeps in the Actions cache, so new builds install over old ones. If the cache is evicted, the next APK needs the old app uninstalled first.

To sign the Kotlin app with a real key, add these repository secrets:

- `FLEET_KEYSTORE_BASE64`: the keystore file, base64-encoded
- `FLEET_KEYSTORE_PASSWORD`
- `FLEET_KEY_ALIAS`
- `FLEET_KEY_PASSWORD`

The Expo app is signed with the Expo template's debug key in both cases. A release key for it needs an Expo config plugin, which is left for when the app goes to Play.

## Versions

The release number comes from the workflow run number: version name `0.1.N`, version code `N`.
