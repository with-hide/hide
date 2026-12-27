# Android app build, store page and release

- Code: `mobile/android/`, `mobile/scripts/build-android.sh`, `mobile/scripts/mini-android.sh`, `mobile/scripts/check-versions.mjs`, `mobile/store/android/`
- Index: [BUILD.md](../BUILD.md)

## The Android app

`mobile/android/` is the Capacitor host that carries the phone web app inside an Android app (`me.grab.hide.android`, Android 9 or later, compiled for and targeting API 36); [ARCHITECTURE.md](../ARCHITECTURE.md#the-android-app-host) owns what it is.
It builds with the same web folder as the iOS app, and its emulator runs on the Mac mini, beside the iOS simulator, so nothing about the build needs node or Rust there.
Its version is `mobile/android/version.json`, which `app/build.gradle` reads and checks as `X.Y.Z`; the version code is 1 in a debug build and the Unix minute of the run in a release ([The release build](#the-android-release-build)).

### Setting up the build machine

The mini holds, under its own account and nothing system-wide but Homebrew's packages:

1. `brew install openjdk@21 android-commandlinetools` (Gradle 8.14 and the Android Gradle plugin 8.13 run on JDK 21);
2. an SDK in `~/Library/Android/sdk`: `sdkmanager --sdk_root="$HOME/Library/Android/sdk" --install "cmdline-tools;latest" platform-tools "platforms;android-36" "build-tools;36.0.0" emulator "system-images;android-36;google_apis_playstore;arm64-v8a"`, then `sdkmanager --licenses`;
3. one emulator, `avdmanager create avd -n hide-android -k "system-images;android-36;google_apis_playstore;arm64-v8a" -d pixel_7`; the Play Store image carries Google Play services, which the code scanner needs.

Together they take about 7 GB (the SDK about 4 GB, the emulator's disk about 2 GB).
The scripts name these paths themselves (`mobile/scripts/mini-android.sh`), so no shell profile on the mini changes.

### Building and running

`bash mobile/scripts/build-android.sh` is the one command.
It runs, on this machine, the phone build, `check-versions.mjs` and `assemble.mjs` as the iOS build does, then `cap sync android`, and copies `mobile/android/` and the Capacitor library it names (from `node_modules`, at the same place relative to it) to `~/hide-android-build/<branch>/` on the machine named by `HIDE_ANDROID_BUILD_HOST` (default `mini`).
There `mini-android.sh`, piped over `ssh`, runs `./gradlew testDebugUnitTest assembleDebug assembleDebugAndroidTest` (the JVM tests and the debug app), boots the emulator, installs the app and its instrumented tests and runs them in the app's own process with its real web view (`BridgeGateWebViewTest`, `ShellNavigationWebViewTest`, `PairingStoreKeystoreTest`, `PushKeyStoreKeystoreTest`, `HidePushServiceTest`, `HidePushPluginTest`, `OpenWebTest`, and `SystemBackTest`, which presses the system back on the built page's sample computer, through the debug build's `ShellTestActivity`); a failing test fails the command.
A test reads its page through `PageScript.read`, which asks again when no answer comes: the web view drops the answer of a script it was given while one page took another's place, which failed one of these tests in most runs on a busy build machine.
It also copies the iOS app's `NoticeWords.swift` to the same place relative to the project, which `NoticeWordsTest` holds the Android words equal to; the JVM tests fail without it rather than pass on nothing.
`HIDE_ANDROID_SKIP_PHONE_BUILD=1` reuses `web/phone-dist`.

`bash mobile/scripts/build-android.sh run` installs the built debug app, launches it, waits `HIDE_ANDROID_SETTLE` seconds (default 15) and captures the screen; `HIDE_ANDROID_CAPTURE=<file.png>` copies the capture back, with the app's log beside it as `<file>.log`.
A pairing link on its standard input (`printf '%s' "$link" | bash mobile/scripts/build-android.sh run`) reaches the app as the App Link a camera would open, and Connect is pressed once the page asks, since an emulator has no camera to point at a screen; the link is in no argument and in no file on the mini.
`HIDE_ANDROID_TAPS` presses, fills and scrolls to elements of the page as `HIDE_IOS_TAPS` does, and `HIDE_ANDROID_APPEARANCE=light|dark` sets the emulator's appearance.
The link, the taps and the clock are read by the debug build only (`app/src/debug/`); the release build has an empty stand-in.
`bash mobile/scripts/build-android.sh clean` deletes the branch's folder there.

For a relay fixture, start `target/debug/hide-relay --listen 127.0.0.1:<port>` and a candidate hided with `HIDE_RELAY_URL=ws://127.0.0.1:<port>/ws` on this machine, and pass `HIDE_ANDROID_RELAY_PORT=<port>` to `build` and each `run`: the phone build connects to `ws://127.0.0.1:<port>/ws`, the assembly admits only that endpoint, SSH forwards the port to the mini and `adb reverse` forwards the emulator's port to it.
Only a debug build may reach cleartext `127.0.0.1`; a release build refuses cleartext traffic.
A pairing code lives five minutes, so show it right before the `run`.

One emulator runs on the mini at a time: a command takes a kernel lock (flock) on `~/hide-android-build/.emulator-lock`, as the iOS release does, waits for it up to ten minutes and then refuses, naming the holder its text records (pid, start time, branch).
The lock ends with the command's shell however that ends, and no program the command starts inherits it.
Everything a command starts it ends on every exit, a failure included: the emulator it booted (the device's disk synced first, since `emu kill` skips the device's own shutdown and a half-written file there loses the web view's later storage writes; then `emu kill` and up to 30 s to exit; a signal to its process group only if it will not stop), the adb server it started on a port of its own (5039, so an adb another program runs is never touched), the port it reversed and the lock.
A command killed before it could (a `SIGKILL`, a lost connection) is cleaned by the next one: holding the lock, that one ends the emulator the killed one recorded in `~/hide-android-build/.emulator-run` the same way (the same pid and start time, so a reused pid is never signalled), and with it the port reversed through it, and the adb server on its port, before it starts its own; `mobile/scripts/mini-android.test.mjs` proves it against stand-ins.
The app's data stays in the emulator between runs, so a pairing survives a restart of the app and of the emulator; the instrumented tests of a `build` remove the pairing items they test, so pair again after a `build`.
Each branch's state is one folder of about 0.25 GB; once 4 other branches hold a folder there, the build refuses and prints them, as the iOS build does.
Gradle's download cache is the mini account's own `~/.gradle`, shared by every branch, and Gradle runs without its daemon, so nothing of a build stays running.

### The Android app's notifications

The app receives notices through Firebase Cloud Messaging ([ARCHITECTURE.md](../ARCHITECTURE.md#the-android-app-host)), on the Firebase project of the relay's Google Cloud project, `dependable-data-513506-p7`, where the Android app `me.grab.hide.android` is registered.
The build applies no Google services Gradle plugin and holds no `google-services.json`: the four values Firebase reads when the app starts (app id, project id, sender id and API key) are `mobile/android/app/src/main/res/values/firebase.xml`, copied from that project's `google-services.json` for the app, and a new Firebase app or key is a change to that file.
They ship inside every APK, so they are public by design; the API key (`Android key (auto created by Firebase)`) is restricted in Google Cloud to Android apps with package `me.grab.hide.android` signed by one of the listed certificates and to two APIs, Firebase Installations and FCM registration:

```bash
gcloud services api-keys update <key id> --project dependable-data-513506-p7 \
  --allowed-application=sha1_fingerprint=<SHA-1>,package_name=me.grab.hide.android \
  --api-target=service=firebaseinstallations.googleapis.com --api-target=service=fcmregistrations.googleapis.com
```

The certificates listed are the build machine's debug key (`~/.android/debug.keystore` on the mini, which signs the emulator's debug app), the release upload key (`~/.config/hide-android/upload-certificate.pem`) and Google Play's app signing certificate (SHA-1 `2F:B6:C8:AF:5B:37:D0:A3:7A:60:6C:EA:D5:3F:BD:FF:1B:6F:11:84`), since a phone installs the app Play signed.
That certificate's SHA-256, `CF:F3:26:B4:5F:A3:D9:04:B6:79:F9:3D:5F:2B:4A:E1:B2:15:8D:55:58:E9:13:85:21:7E:FF:BA:09:58:FD:DE`, is the one the hosted phone site's `assetlinks.json` names (`ASSOCIATIONS` in `scripts/phone-release.mjs`); read both from an APK Play made (Play Console, App bundle explorer, Downloads, the signed universal APK, through `apksigner verify --print-certs`), and when Play's app signing key changes, change both in the same pull request.
An `--allowed-application` list replaces the earlier one, so an update names every certificate, and a build signed by a certificate not listed gets no token (`token_unavailable` on the switch).
The relay's own access to FCM is its service account's, not this key ([RELAY_PROTOCOL.md](../RELAY_PROTOCOL.md)).
An emulator gets a token only once Google Play services has checked it in with Google; one whose check-in keeps failing (`AUTHENTICATION_FAILED` or `bad security token` in its log, `token_unavailable` on the switch) checks in again after `adb shell pm clear com.google.android.gsf` and `adb shell pm clear com.google.android.gms`, which leaves the Hide app's data alone.

### The upload key

Play App Signing holds the app signing key, which Google made and keeps; ours is the upload key, which only proves to Play that a bundle came from us, and which Play can replace on request.
It lives on the mini in `~/.config/hide-android/` (mode 700), beside nothing else of Hide's:

| File (mode 600) | What it is |
| --- | --- |
| `upload.p12` | the PKCS12 keystore: alias `upload`, RSA 4096, self-signed `CN=Hide Android upload key`, valid until 2054-03-31; made 2026-11-13 |
| `upload-certificate.pem` | its certificate; SHA-256 `12:F9:F3:EF:BA:C0:09:AA:76:4B:DC:6E:F7:D0:DC:98:B5:69:B4:82:B8:5E:40:29:DA:C6:B8:80:24:7A:9B:0C`, the `uploadCertificateSha256` of `mobile/android-release-expect.json` |
| `release.env` | the release's secrets as `KEY=VALUE` lines ([The release's secrets](#the-android-releases-secrets)) |
| `play-service-account.json` | the Play service account's key, once the Play account exists |

The backup is the keystore and its certificate in the encrypted disk image `hide-android-keys-backup-2026-11-13.dmg` (AES-256) in the operator's iCloud Drive, and two entries in the Passwords app (iCloud Keychain): `Hide Android upload key` (the keystore's password, which PKCS12 makes the key's too) and `Hide Android keys backup dmg` (the image's passphrase).
The image was read back after it was made and its keystore compared equal to the mini's.
To restore the key to a build machine: open the image with its passphrase, copy `upload.p12` and `upload-certificate.pem` into `~/.config/hide-android/` (`chmod 700` the folder, `600` the files), and write `release.env` from `mobile/android-release.env.example` with the password from the Passwords app.
A key that is lost or leaked does not lose the app: make a new upload key (`keytool -genkeypair -storetype PKCS12 -keyalg RSA -keysize 4096 -validity 10000 -alias upload`, the password through `-storepass:file`), ask for an upload key reset in Play Console (Setup, App signing) with its certificate, back it up the same way, and change `uploadCertificateSha256` in a pull request.

### The Android release build

`bash mobile/scripts/build-android.sh release` makes a signed release bundle (AAB) and uploads it to Play's internal testing track.
It refuses tracked changes, a commit that is not on `origin/main`, a commit that already has an upload record (the mini's `~/hide-android-build/uploads.log`, whose last line for the commit decides; `HIDE_ANDROID_RELEASE_AGAIN=1` uploads it again on purpose), `HIDE_ANDROID_SKIP_PHONE_BUILD` and `HIDE_ANDROID_RELAY_PORT`; it runs everything `build` runs (the phone build, the pin check, `cap sync`, the JVM tests and the instrumented tests on the mini's emulator, and a failing test stops it before anything is signed), and then, on the mini (`mobile/scripts/mini-android-release.sh`, piped over `ssh`):

1. takes the machine's Android release lock (`~/hide-android-build/.release.lock`, a kernel lock like the iOS release's, refused naming the holder) and reads the secrets, checking all of them, the keystore's password against the keystore among them;
2. builds the bundle unsigned with `./gradlew bundleRelease -PhideVersionCode=<code>`: Gradle is handed no secret;
3. signs it with `jarsigner` and the upload key, verifies the signature (no entry it does not cover) and reads its signer's certificate with `keytool -printcert -jarfile`;
4. unpacks the signed bundle and runs `mobile/scripts/check-release-aab.py` on it ([Release checks](#android-release-checks)); one failed check stops the command with every failure named;
5. uploads it with Play's publishing API through one edit: the bundle (Play's answer must name the same version code and SHA-256), the internal track's release with status `completed`, and the commit of the edit; the upload record gets a line when the bundle starts to go and another when the edit is committed.

`HIDE_ANDROID_NO_UPLOAD=1` stops after the release checks, before anything is sent to Play, and keeps the checked bundle on the mini as `~/hide-android-build/<branch>/signed.aab` (`HIDE_ANDROID_BUNDLE_OUT=<file.aab>` copies it back); it may run from a branch, so a change to the command is proven before it merges, and it is how Play's first build is made, since Play's API cannot upload a new app's first build and it goes up by hand in Play Console (the `android-release` skill in with-hide/hide-private has Play's steps in order).
On the mini (2026-11-13) a whole no-upload run took about 8 minutes, most of it the phone build and the emulator's tests; the bundle is about 34 MB.

**Version and version code.**
The version name is `mobile/android/version.json`; Play orders builds by the version code alone, which is the Unix minute the command takes after the tests (`node mobile/scripts/release-version.mjs android`): it rises with every run, a second run on the same commit takes a new one, it stays under Play's limit of 2100000000 until the year 5962, and nothing is edited by hand.

**What a release owns.**
`mini-android-release.sh` lists, in one place, what a run creates, and one cleanup removes exactly that on a normal end, a failed step, TERM, HUP or INT, and a closed standard output: the lock (its text emptied), the work folder `~/hide-android-build/<branch>/release/` (the unsigned and the signed bundle, the unpacked bundle, the signers, the API's answers, the temporary folder), a curl still talking to Play, and a Play edit it opened and did not commit, which it deletes so nothing it uploaded reaches a track (the record gets a `deleted` line, and that commit may run again).
Gradle runs in a process group of its own with a 20-minute bound, so a bound or a signal ends it with every process it started; signing is bounded at 5 minutes, each API call at 2 and the upload at 30.
What stays: `release.log` (redacted and searched), the machine's `uploads.log`, the empty lock file, Gradle's unsigned release outputs in the branch's project, and after a no-upload run `signed.aab`; `clean` removes the branch folder.
A `build`, `store-shots` or `clean` of the branch a release is running from, and a second release of any branch, are refused while the lock is held.

#### The Android release's secrets

Four values, registered in `mobile/android-release-env.json` (each key, its shape, and what it is for), shown by `mobile/android-release.env.example`, and held equal by a test: the keystore's path, the key's alias, the keystore's password, and the path of the Play service account's key file, which only an upload needs.
They are read from `~/.config/hide-android/release.env` (mode 600) as `KEY=VALUE` lines, never run, and never from the environment: a value in the environment would reach every program the run starts, Gradle among them, so one found there stops the command.
They stay in variables of the script's shell that are never exported.
The password reaches `keytool` and `jarsigner` through a pipe (`-storepass:file /dev/fd/N`); signing runs in the foreground for that reason, since a background step does not inherit the pipe.
The service account's private key reaches `openssl` through a pipe to sign a one-hour assertion, which reaches curl on its standard input and is traded for an access token, which reaches each API call as a header read from curl's standard input; none of them is ever an argument, a file or an environment variable.
Every line the tools print passes through a filter that replaces the password and the token values with their names and anything shaped like an access token (`ya29.`) or an assertion with `<token>`; before a failed step shows the end of its log, and at every exit, the log is searched for those values and shapes and for a PEM private key header, and a log that holds one is deleted and the command fails.
The command checks every value before it builds, in one report naming the key and the kind of problem, never a value: a missing key, a wrong shape, a file another account can read, a password that does not open the keystore, a service account file that is not one.
`mobile/scripts/mini-android-release.test.mjs` runs the script with stand-ins for Gradle, keytool, jarsigner, unzip and curl (and the real openssl): it proves that no secret reaches an argument, an environment, the output or the log, that the token reaches Play only as a header, that the edit is deleted when the commit fails, the bundle's version code differs or the upload is interrupted, and that a run leaves no work folder or held lock after a failure or a TERM.

#### Android release checks

`mobile/scripts/check-release-aab.py` reads the signed bundle, not the project: the manifest and the XML resources in the compiled form the build wrote (aapt2's XmlNode protocol buffers, read with Python's standard library, the `python3` macOS's command line tools carry), so a setting that never reached the bundle cannot pass.
It lists every failed check, and the upload never starts after one; `mobile/scripts/check-release-aab.test.mjs` writes a bundle in that form, spoils each fact in turn and requires its check to fail.

| The signed bundle | Must be |
| --- | --- |
| Identity | package `me.grab.hide.android`, the version and version code the command passed, minimum SDK 28, target SDK 36, the base module only |
| Debug left out | not debuggable, not test-only, no class or string of the debug build's inputs (`hide_debug_`, `hide-debug-`, `ShellTestActivity`) in its code |
| No cleartext | no `usesCleartextTraffic`; the network security configuration the app names refuses cleartext in its base and in every part, has no debug overrides, trusts no user certificates, and has no qualified copy that would replace it on some phones |
| Nothing leaves the phone | `allowBackup` false, and data extraction rules that exclude every domain from both cloud backup and device transfer and include nothing |
| Permissions | exactly the list in `mobile/android-release-expect.json`: today `INTERNET`, `POST_NOTIFICATIONS` (asked only when notifications are turned on) and `RECORD_AUDIO` (asked on the first press of the microphone, [voice-input.md, On the phone](../ui-behavior/voice-input.md#on-the-phone)), and from the libraries `ACCESS_NETWORK_STATE` (ML Kit's code scanner and Firebase), `WAKE_LOCK` and `com.google.android.c2dm.permission.RECEIVE` (Firebase Cloud Messaging, [The Android app's notifications](#the-android-apps-notifications)) and the app's own `DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION` (AndroidX), which it also declares; no camera (the scanner runs in Google Play services) and no advertising id; a node that adds a permission adds it there in the same change |
| Exported components | exactly the list: the app's `ShellActivity` (the launcher and the pairing link), Firebase's `FirebaseInstanceIdReceiver`, which only a holder of `com.google.android.c2dm.permission.SEND` (Google Play services) can reach, and AndroidX's `ProfileInstallReceiver`, which only a holder of `android.permission.DUMP` can reach |
| Web view | Capacitor's configuration: web view inspection off, logging none, no server url or cleartext, no allowed navigation, no mixed content |
| Native libraries | exactly the four in `mobile/android-release-expect.json`: `libdatastore_shared_counter.so` for arm64-v8a, armeabi-v7a, x86 and x86_64, from AndroidX DataStore (`androidx.datastore` 1.1.7, which `firebase-common` brings with Firebase Messaging); they are aligned to 16 KB pages as Play requires, and only multi-process DataStore loads them, which Firebase does not use; a Firebase or DataStore update that changes them changes this list, and any other native library fails |
| Web bundle | every file of `assets/public/` is in the manifest `bundle-manifest.mjs` made after `cap sync` (`android`), with its SHA-256, and none is missing |
| Signature | signed by the upload key alone (the certificate's SHA-256 is `uploadCertificateSha256`); `jarsigner -verify` finds no entry the signature does not cover |

### The store page of the Android app

`mobile/store/android/` is the Google Play page as source: the text in `metadata/` (the layout fastlane's `supply` reads: one folder each for `en-US` and `ko-KR` with `title`, `short_description`, `full_description` and `changelogs/default`), `play-forms.md` (the answers for the Play Console forms that are not text, with the reason for each: data safety, content rating, target audience, ads, app access, countries and store settings) and `shots.json` (which of the iOS shots Play shows, in which order, the sizes, and the Play locale of each language).
The words and steps of a shot stay in `mobile/store/shots.json`, so the two stores say the same things; `shots.json` here only names them.
Nothing here is uploaded by any command; the person who owns the Play Console account enters it there.
`mobile/scripts/check-store-text.mjs` (run by `bash scripts/verify-web.sh mobile test`, with the iOS page) fails a Play field over Play's limit (title 30, short description 80, full description 4000, release notes 500), another company's product name in the title or the short description, a description that names an agent without saying Hide is independent of its maker or whose first two lines do not say it works with Hide from withhide.dev, an emoji or a word of four or more capital letters, a title other than the decided one, a missing file or locale, and a shot list that is not Play's size or names a shot that does not exist (`store-limits.mjs` holds the limits and the names).

`bash mobile/scripts/build-android.sh store-shots` makes the screenshots, the feature graphic and the icon.
It does the same phone build and copy to the mini as `build`, builds the debug app without tests, and there takes the emulator lock and runs the app in demo mode, one shot at a time, with the debug inputs of [a run](#building-and-running): the screen is set to 1080x1920 (and put back on exit), Android's own demo mode fixes the system bar at 9:41 with a full battery and signal, the app's language is set to the shot's Play locale (`cmd locale set-app-locales`), appearance is light, and the page's clock starts at the same time as the iOS shots'.
The app writes `hide-debug-taps` when the last step is pressed, and the script waits for it as the run does, so a shot whose steps did not finish stops the run instead of being captured.
The raw captures come back to this Mac and `mobile/scripts/store-shots.mjs compose-android` frames each in a device frame with its headline, as the iOS shots are, and writes the layout `supply` reads under `HIDE_STORE_SHOTS_OUT` (default `agents/runs/android-mission/store-assets`): `<locale>/images/phoneScreenshots/<file>.png` at 1080x1920 (24-bit, no alpha), `<locale>/images/featureGraphic.png` at 1024x500 (24-bit, the first shot's capture beside its words) and `<locale>/images/icon.png` at 512x512 (32-bit; the iOS app's icon art, which is a full square of the Android icon's background and owl).
`compose-android` refuses a capture that is not 1080x1920, so a capture of another device or a failed screenshot is never framed.
The shots carry no notification: the app's notifications are the system's own and are not part of a screen capture.
The images are run artifacts and are never committed ([Evidence](../contributing/pull-requests.md#evidence)).

### In CI

The release gate's own tests (the check, the release command, the secrets registry) are node tests in `mobile/` and run in the `checks` lane.
The `Android app` lane of `pr.yml` runs the JVM tests and a debug build on Linux, on the runner's own Android SDK, for a change under `mobile/android/` ([TESTING.md](../TESTING.md#how-many-jobs-a-run-starts)); the instrumented tests need an emulator and run only through `build` above.
