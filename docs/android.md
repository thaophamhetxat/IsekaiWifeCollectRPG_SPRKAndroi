# Android build: open work

What is left before the Android build (the HybridCLR prototype in `client/android/`) is
more than a test build. How to build, install and test it is in
[client/README.md](../client/README.md#android).

Current state: on BlueStacks it starts in about 3 seconds, logs in (local server or a
server added in the in-app list), reaches the lobby at the display's refresh rate
(144 fps measured) and plays campaign battles.

## Needs testing

- **Real phones.** Everything so far ran on BlueStacks only (x86 host, ARM translation).
  Check startup, rendering, memory and thermals on ARM phones and other screen sizes.
- **World-map pinch zoom.** Now zooms by the change in finger distance (the old code
  averaged both fingers' movement, which cancels out for a pinch). Not tried on a touch
  screen yet.
- **Battles beyond the campaign.** PvP, co-op, dispatch, long sessions. Battle frame
  times have not been measured (`measure_battle.sh` taps stage 1-4, whose position on
  the map depends on progress).
- **Windows after the shared-code changes.** The Android changes in `client/managed`
  are runtime-guarded and keep Windows behaviour, but have not been run through
  [client automation](client-automation.md). The login-logo fallback in
  `SprkLoginPresentation` and the world-map pinch change are not in a Windows release
  yet.

## Rendering and content

- Some UI panels render as solid black boxes (the attendance reward banner, a shop
  panel); probably render textures or effect shaders.
- Bundles that exist only in the Windows set (skill effects, pets, scenario voice,
  `NguiAtlas_Icon_Item_Item9`, …), the Low tier, the languages other than English,
  Portuguese and Spanish, and SPRK's changed bundles are converted from Windows
  (`dev.py assets`, below). Converted bundles are not yet checked on a device.
  (The four Windows-only "heroes" `Ybb`, `lisa`, `capy` and `testtest` are Mixamo-rigged
  test models that nothing references, not released heroes.)
- 6 of the 245 GLES shaders report as unsupported. The Vuplex web-view shaders have no
  Android build (web views are Windows-only).
- `resources.assets` keeps the Windows texture formats (DXT/BC). BlueStacks shows them;
  phones without S3TC need checking and probably transcoding in the repacker.
- 9 MonoBehaviour script types are repacked with base fields only, because UnityPy cannot
  generate their fields (the repacker lists them); their serialized settings load as
  defaults.

## Input

- Mouse-wheel zoom does nothing on BlueStacks: the game reads the wheel through Unity's
  legacy input, which does not receive it there (switching the app to the classic
  Android Activity did not help). Low priority while phones are the target.

## Performance

- All game code is interpreted by HybridCLR. Options if battles are slow: incremental GC
  (`PlayerSettings.gcIncremental`, currently off), or compiling the game assemblies into
  the player ahead of time.
- Scene loads stall for 0.4–1.7 s while bundles, atlases and models load (as on Windows).
- An x86_64 build for emulators was set aside; BlueStacks runs the ARM64 build through
  its translation layer.
- **Frame rate.** Optimized Frame Pacing (Swappy) is off: on some phones it ran every
  Max Frame choice at half speed (30 → 15, 60 → 30, 144 → 60), apparently pacing for a
  120 Hz panel that the phone was driving at 60 Hz. `FrameManager.ApplyDisplayRefreshRate` asks
  Android for the slowest display mode that fits the chosen frame rate (window
  `preferredDisplayModeId`; the fastest mode for Auto), because Android otherwise keeps
  90/120/144 Hz panels at 60 Hz. Some vendors' power managers can still cap a game at
  60 Hz; the app cannot override that.

## Game code

- **Compiled into the APK (default).** `sync_inputs.py --mode aot` stages the game DLLs as
  Android plugins (`Assets/Plugins/GameCode`) and IL2CPP compiles them, like the original
  game; HybridCLR is off. Measured before this change: with every game assembly run by the
  HybridCLR interpreter, a Galaxy Note 10 averaged 33.6 fps on stage 1-17 (auto) with the
  main thread at 100% of a core and the render thread at 16-58%; halving the resolution
  did not help. `--interpreted` builds the old way (needed for `dev.py hot`).
  - Unity runs `[RuntimeInitializeOnLoadMethod]` hooks of compiled assemblies at launch,
    before the server picker; `SprkGradlePostprocess` removes the game's entries from
    `RuntimeInitializeOnLoads.json` so SprkBootstrap still calls `UnityStartup` itself
    after the update and content mount.
  - The game's `Assembly-CSharp` plugin would clash with a Unity-built `Assembly-CSharp`,
    so the project has no loose scripts (HybridCLR's generated references go to
    `SprkBootstrap/Generated`, inside the bootstrap's asmdef).
  - `link.xml` keeps the game assemblies whole (reflection, serializers).
- **Embedded resources:** read them with `SprkEmbeddedResources.Read(assembly, name)`, never
  `Assembly.GetManifestResourceStream`. The game's assemblies are loaded from bytes by
  HybridCLR, and il2cpp looks for their resources in `Data/Resources/<name>-resources.dat`,
  which does not exist for them, so the stream is null on Android. Images, meshes and other
  resources then go missing on Android only (the Mask of xdd model and icons, Maya's
  composed icons, the chat atlas). The helper falls back to reading the assembly image:
  bytes the bootstrap registers (`SPRK_HOT_DLL:<name>`, APKs built after this change) or
  the updater's `sprk/hot/<name>.dll.bytes`.

- `LoginEncrypter` cannot decode the server certificate under IL2CPP (*"Unable to decode
  certificate"*). Login works because SPRK uses token authentication, but the encrypted
  login id is empty. Decoding the PEM to DER first did not help.
- Saved logins and the server list are stored unencrypted in the app's private storage;
  the Android Keystore would be the next hardening step.

## Game updates and assets from the server

Goal: the APK installs on its own and gets everything else from the server it connects
to, instead of `adb push`. Windows does this through SprkLauncher
([game assets](game-assets.md)).

**Done: code and platform-neutral data.** After the server picker, the bootstrap
(`SprkUpdater`, rules in `SprkUpdate.cs`) installs from the server's signed release
manifest, the same one SprkLauncher uses:

- with the game compiled into the APK: no assemblies. The APK carries the SHA-256 of its
  game DLLs (`game-code.txt`); when the release's `Assembly-CSharp`/`Sprk*.dll` differ
  (changed, added or removed), the player is asked to download the new APK
  (`SprkUpdate.ApkDownloadUrl`, a fixed Google Drive link) or to play anyway. No version
  numbers to maintain: an APK for players must be built from the release's own DLLs
  (`dev.py build --release-code <manifest URL>`), since a local compile need not be
  byte-identical to CI's;
- with an interpreted APK: game assemblies (`Assembly-CSharp`, every `Sprk*.dll`) into
  `sprk/hot/`, so new features (for example a new `Sprk*` assembly) need no new APK;
- tables, localization, video and the platform-neutral patch files SPRK changed into
  `Documents/Patch/StandaloneWindows/` (about 750 MB). A release carries only the
  `PlainAsset` files SPRK changed; the game's own `PlainAsset`, `LoginPresentation`,
  `ContentsDefine` and `AiScript` come with the Android asset set (below);
- not Windows asset bundles, and not the game's patch records (`PatchInfo/`,
  `patch.json`, `patch.bjs`), which the game's downloader owns on Android.

The manifest is verified with `config/client-update-public.pem`, built into the APK
(unsigned manifests only from 127.0.0.1). A server's update URL defaults to
`<its origin>/updates/stable/manifest.json` (Local: port 8081); an added server can set
another. Downloads resume, run four at a time and are hash-checked before they replace a
file; unchanged files are not re-hashed (size and write time). If the server cannot be
reached, the player can retry or play the installed version. Unattended dev runs
(`server:local`) skip the update, so `dev.py hot` and `push_patch.sh` keep working.
`dotnet run --project client/android/UpdateTests` checks the rules against the local
release. Runs on phones (tested on a Galaxy S25 Ultra against the public server).

**Android asset bundles: a maintained set converted from Windows.** The Windows client
(`../sprk-client`) is the source of truth for assets; `python client/android/dev.py assets`
builds `../sprk-android/build` from it (`content/build_android_assets.py`):

- the platform-neutral data outside `Assetbundle/` (`PlainAsset` node trees and cutscenes,
  `LoginPresentation`, `ContentsDefine`, `AiScript`; about 4,100 files) is the Windows
  client's, as it is (hard link): the same selection as the Windows asset set. Without it
  phones lacked `NodeTree/Common/Cinema.bjs` (black Hall of Heroes and Dressing Room),
  cutscenes and effect node trees; BlueStacks only had them from `adb push`;
- a bundle unchanged from the original game, which the original Android set
  (`../sprk-android/base-apk/Assetbundle`) has, is used as it is (hard link);
- a bundle SPRK changed, or that Android lacks (Windows-only content and the whole Low
  tier, about 9,000 bundles), is converted (`content/convert_bundles.py`): Android target
  platform, DXT/BC textures transcoded to ETC2, shader references kept (the Android
  `CAB-Shader` has the same shaders under the same path IDs), and Unity built-in shaders
  that a bundle embeds as D3D builds redirected to GLES builds (`Standard` and
  `Particles/Standard Unlit` in `sprk-shaders.unity3d`, the legacy transparent shaders
  in the player's built-in resources);
- `BundlePack.bin` (the bundle index, platform-neutral: names and flags only) comes from
  Windows; the original Android index predates content the tables use. The shader bundle
  the game loads (`Unity_2018/Shader.unity3d`) is the original Android one.

Run `assets` again after changing Windows assets; only changed bundles are converted again
(state in `../sprk-android/build/.sprk-android.json`). It needs `content/shader-map.json` (tracked; `content` rewrites it, and CI uses it to convert edited bundles).
`push_patch.sh` pushes `../sprk-android/build` once it exists.

Published for the game's patch downloader as the `Android` asset set (see
[game assets](game-assets.md#publish)): with `SPRK_ASSETS_CDN_URL` set on the game server,
the game downloads its quality tier and language from the update service. Tested on
BlueStacks: 11,308 Low-tier English bundles downloaded and verified, then the lobby. The
original Android set had no Low tier (8,014 files missing); the converted one has it.
The repacked built-in content (scenes, `Resources`, MonoScripts and shaders, ~440 MB)
is inside the APK (`StreamingAssets/sprk/content/`, staged by `SprkAndroidBuild` from
`../sprk-android/bootstrap/content/`), so an installed APK starts the game on its own.
A copy under `sprk/content/` on the device would take precedence; `push_content.sh` now
removes such copies and only writes the dev index (start scene, `server:local`).

## Distribution

- The package id is `com.sprk.hybridprobe`. Changing it makes a new app (the 8.6 GB
  patch folder and saved logins must be set up again).
- APKs are signed with the release key in `../sprk-android/signing/` (`dev.py signing`
  creates it; copy it to every build machine and keep a backup). Android only installs an
  APK over one signed with the same key; APKs from before this key were debug-signed by
  whichever PC built them, so players uninstall once to move to the first release-signed
  APK. The version code is minutes since 2025 (each build installs over older ones); the
  version name is the UTC build time.
- Release flow: merge (CI publishes the release), `dev.py build --release-code
  https://<server>/updates/stable/manifest.json`, upload the APK over the Google Drive
  file (keep the same file so the link stays valid). Until then, players on the server
  are asked to update and can play anyway on their current APK.
- The APK carries the built-in content (about 440 MB, so a new APK is needed when
  `content` is rebuilt); code and data come from the server's release and asset bundles
  from its asset store. There is no CI build of the APK yet.
- Remote servers must serve `host.json` over HTTPS (plain HTTP only works for loopback),
  so a phone away from the PC needs an HTTPS server.

## Offline APK: copying the data folder to a phone

The offline APK (embedded `libkr_server.so`, no server) reads game data from
`/sdcard/Android/data/com.sprk.hybridprobe/files/sprk-client/`: the Android asset set
(`../sprk-android/build/`, without `.sprk-android.json`) plus `TableData/`, `TableJit/`,
`LocalizationJit/` taken from a `build_client_release.py --check-only` tree (they are not
in `build/`, and the offline boot downloads nothing), and `PatchInfo/patch.json` (the
published Android asset version) with `PatchInfo/LastBuildVersion.txt`.

- Do not copy into `Android/data` with Windows Explorer (MTP): folders created that way
  belong to the media provider, and the game cannot enter them. Explorer is also far too
  slow for ~33,000 files (about 23 hours against minutes with adb).
- Install the APK first, then `adb push` each folder (`adb push --sync` resumes after a
  disconnect).
- On a real phone, `adb push` creates folders owned by `shell` with mode `2770`, which the
  app's own user cannot traverse (BlueStacks does not enforce this). After every push run
  `adb shell chmod -R a+rwX /sdcard/Android/data/com.sprk.hybridprobe/files/sprk-client`
  (the game also writes there: `patch.bjs` and `PatchInfo/`).
  If `sprk-client/` itself was created by MTP, rename it, `mkdir` a new one from
  `adb shell`, `mv` the contents across and `rmdir` the old one before the `chmod`.
- Symptoms of the permission problem: `DirectoryNotFoundException` for files that exist
  (for example `LoginPresentation/catalog.json`), or, with read-only access,
  `UnauthorizedAccessException` on `sprk-client/patch.bjs` and the Title screen stuck on
  "Start Parallel Download" after the download reports complete.
