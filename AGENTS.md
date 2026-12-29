# Repository guidance

## Project

`edsh` is a Tauri v2 native shell around the official DeepSeek Harness (DSH)
web application. The app name shown to users is DSH Lite. It does not bundle or
modify DSH: it launches the user's configured command and hosts the resulting
web UI in the system WebView (loopback by default, or the LAN address when the
user enables LAN sharing).

Supported primary target: Linux desktop (GTK3 + WebKitGTK 4.1). The Tauri code
avoids platform-specific shortcuts where possible, but install scripts and
tray integration are Linux-focused.

## Layout

- `src-tauri/src/main.rs` — client lifecycle, harness process management,
  windows, tray, downloads, navigation policy, notifications, IPC commands.
- `src-tauri/src/settings_overlay.js` — settings control, panel, page
  notification bridge, download toast and update badge/panel injected into
  every client window through an initialization script.
- `src-tauri/build.rs` / `capabilities/default.json` — declare the `lite_*`
  commands and allow only them plus the notification plugin's
  permission/notify commands for the local splash and loopback DSH origins;
  `ShareState` adds those permissions at runtime for the active LAN origin,
  excluding the local-only safe-mode recovery command.
- `plugin/` — optional DSH profile plugin (`dsh-lite-shell`) used for
  notifications in shell-first mode and the legacy plugin/direct launcher.
  Its `package.json` declares `engines.dsh` (currently
  `>=0.4.0-rc.1 <0.5.0-0`) so DSH skips the bundle on unsupported runtimes.
- `dist/index.html` — local splash screen.
- `src-tauri/icons/` — original app icon; `icon.svg` is the source for the
  32/128/512 PNGs (regenerate with ImageMagick, `-depth 8 -strip`).
- `scripts/` — install and isolated test helpers.
- `packaging/` — desktop entry, config example and update manifest example.

## Runtime contracts

- Default mode is shell-first. `DSH_LITE_URL` or a positional URL selects
  direct/plugin mode.
- The launcher runs the configured command via `$SHELL -lc`, with stdin
  closed, stdout/stderr captured, a new process group, and a parent-death
  signal. The command must print `dsh web: <url>`.
- Wrap that shell command with the `\x1eDSH_LITE_START\x1e` marker on both
  stdout and stderr. Readers drop login-shell profile output before the
  marker (bind warnings, version-manager banners) and flush the buffered tail
  only if the marker never arrives, so shell startup failures still surface.
  Never show the marker in the splash.
- Keep the terminal quiet by default: routine lifecycle, page, download and
  notification logs are gated by `DSH_LITE_VERBOSE`; errors still go to
  stderr and the window. The splash remains the user-visible startup log.
  On Linux, drop only warning-level `libayatana-appindicator` GLib messages,
  since that deprecated tray binding warns on every launch.
- Create the main window with the tokenized URL as its **initial navigation**.
  Navigating from an already-loaded local page makes WebKit attach markers
  that DSH's trust fence rejects, producing the "Connect to this Host" page.
- Keep the startup splash separate from the main window. Splash status updates
  must only touch the splash page.
- On ready, destroy splash after creating main. Every exit path must stop the
  entire harness process group synchronously; do not replace this with a
  detached reaper that can die with the app.
- Notifications from the plugin are JSON on stdout with the prefix
  `dsh-lite-notify: `. In plugin/direct mode the client reads the same shape
  from stdin.
- Notifications may carry a `sessionId`; store it in the notification's
  `extra` payload, restore the main window on action, and hand it back to the
  page through `window.dshShell.onNotificationClick` and the
  `dshshell:notification-click` DOM event. The notification plugin's page
  init script invokes `plugin:notification|is_permission_granted`, so the
  capability must keep the three notification allow permissions.
- The settings overlay belongs on `document.documentElement` inside a Shadow
  DOM so DSH page styles and body replacement cannot remove it. Keep the
  control icon-only at the bottom-right corner.
- Shell-owned UI (splash, settings overlay, download toast and error/recovery
  page) follows the system light/dark theme through `prefers-color-scheme`.
  Keep the shared colors in `dist/index.html`, `PAGE_THEME_SCRIPT` in
  `src-tauri/src/main.rs` and `OVERLAY_THEME` in `settings_overlay.js` in sync.
- The window-state plugin owns only POSITION and MAXIMIZED. Do not re-enable
  its SIZE flag on Linux/GTK: Tao's `inner_size()` includes the client-side
  decorations while `set_size()` sizes the content, so the saved size grows
  the window on every launch. `main` persists its logical content size in
  `.window-size.json` under the app config dir and clamps it to the monitor
  work area; fall back to `available_monitors()` when `primary_monitor()` is
  unavailable on Wayland.
- Remote IPC is intentionally narrow: only settings, restart, quit, download
  reveal, notification and the local-only safe-mode recovery commands (plus
  the notification plugin's permission/notify commands), and only for
  `main`/`splash` and loopback origins plus the active LAN origin of `main`.
  Keep `lite_recover_profile` local-only: remove its permission from the
  permissions copied into the LAN capability and recheck the calling window's
  label/origin in the Rust handler. `lite_reveal_last_download` opens only the
  last stored download directory; never accept a path from the page. Never
  expose arbitrary commands, filesystem access, or unrestricted shell
  capability to the web page.
- Settings are merged into the existing config document, so keys owned by
  other features survive a panel save. The panel owns `webNotifications`
  (the `window.dshShell.notify` toggle) and `language` (`zh` / `en`, absent =
  follow the system locale); the tray menu labels must follow the same
  effective language.
- On a successful download, store the path and emit
  `dsh-lite-download-finished` to `main`; the overlay shows the completion
  toast and its reveal button.
- LAN sharing uses DSH's native `--host <lan-ip> --trusted-host <lan-ip>`
  flags forwarded through `DSH_LITE_WEB_ARGS`. Keep the default command
  referencing that variable; append the flags at launch for simple single-line
  commands that do not reference it, and leave other custom commands alone so
  LAN sharing stays inactive instead of breaking their shell syntax. The
  setting is shell-first only.
- Normalize the legacy default command (the old default without
  `DSH_LITE_WEB_ARGS`) to the current default when reading either the
  environment or config command. Existing saved defaults must keep working
  with LAN sharing without asking the user to edit them.
- When a LAN launch is active, the harness ready URL must use the chosen LAN
  IP. Store its tokenized URL only then, expose it through
  `lite_get_lan_share` with a locally generated SVG QR, and add a runtime
  Tauri capability for `http://<lan-ip>:*` on the `main` window with the same
  permissions as `capabilities/default.json` except the local-only safe-mode
  recovery before the window loads. Without that capability the overlay IPC
  fails on the LAN origin. Toggling `lanShare` requires a harness restart,
  which changes the port and token.
- Never log the share URL or its token; verbose harness-ready logging must stay
  redacted.
- Self-update takes no arguments from the page: the manifest URL comes only
  from `DSH_LITE_UPDATE_URL` or config `updateUrl`, and the artifact URL must
  use HTTPS (HTTP only for loopback) and provide a 64-character hex sha256.
  Compare `build` when present, otherwise the version, require the checksum
  before install, and write a temp file in the executable's directory before
  replacing the running binary. The restart helper waits for the old PID,
  drops direct/plugin mode environment variables, and execs the new binary.
  Update HTTP requests resolve the proxy from config `proxy`, then
  `HTTP_PROXY`/`HTTPS_PROXY`/`ALL_PROXY`, then the GNOME system proxy on Linux;
  retry manifest and download failures up to three times, and verify the
  downloaded byte count before the SHA-256 check.
  Auto-check is throttled to 24 hours with a timestamp under
  `XDG_STATE_HOME/dsh-lite`; never make the manifest/artifact URL page
  configurable through the update commands.
- Update state is emitted to `main` as `dsh-lite-update`; the overlay listens
  for it, shows a badge on the gear button and renders the update section in
  the settings panel. Keep the page-side update UI functional when the main
  window is served from the LAN origin.
- Shell-first safe mode mirrors DSH Desktop's profile recovery. Back up the
  web profile's `cordis.patch.yml` to a unique `cordis.patch.yml.bak-<unix-ms>`
  sibling and reset `dsh.profile.bundles` to the shipped web template
  (`@deepseek-ai/dsh-base`, `@deepseek-ai/dsh-web-app`). Preserve dependency
  declarations, `node_modules`, other manifest fields, the home-level patch
  and other profiles. Keep `DEFAULT_WEB_PROFILE_BUNDLES` in sync with DSH's
  web template. The goal is for DSH to start so the user can update, remove or
  re-enable installed bundles from the Plugins page.
- Auto recovery applies only to a pre-ready startup failure where DSH stderr
  reports `dsh: startup failed:` with a failed `Package:` outside the
  `@deepseek-ai/` scope, the failed command targets the DSH web profile and
  does not set `DSH_HOME`, and the web profile has a non-default bundle list
  or meaningful patch. Wait for the stderr reader to finish before deciding.
  Other local shell-first failures show the same recovery button unless the
  launch command overrides `DSH_HOME`; the page must say it resets the web
  profile. Recovery stops the harness, resets the profile, shows a one-time
  notice/native notification, and restarts in-process. Reuse an existing
  `splash` window when rebuilding (destroying it and immediately recreating
  the same label races); clear the notice when the main window opens.
- On Linux startup, if desktop integration already exists, sync the installed
  hicolor PNGs from the embedded 32/128/512 icons and refresh
  `icon-theme.cache` when it is older than the icon. `scripts/install.sh`
  installs all three sizes and refreshes the icon/desktop caches; do not
  create integration when no installed icon exists.
- On Linux the window app ID used for desktop association (Wayland
  `xdg_toplevel.app_id` and X11 WM_CLASS) comes from GLib's program name in
  the GTK3 backend; Tauri's `enableGTKAppId` registers the GtkApplication ID
  but does not change it. Set `glib::set_prgname` to the identifier before
  GTK init, keep the desktop entry basename and `StartupWMClass` on that same
  identifier, and keep `APP_ID` in sync with `tauri.conf.json` and the
  installed icon names. Without this GNOME cannot match the window to
  `dev.ecl.dsh-lite.desktop` and shows the generic gear icon in the dock.
  Verify with `WAYLAND_DEBUG=1` that `xdg_toplevel.set_app_id` matches; the
  single-instance plugin (name suffix `.SingleInstance`) must still intercept
  a second launch before GtkApplication registration.
- Node discovery should prefer a supported Node ≥ 24.9 without hard-coding
  machine-specific toolchain paths.

## Development checks

```bash
node --check src-tauri/src/settings_overlay.js
node --check plugin/lib/index.js
cd src-tauri && cargo fmt --check
cd src-tauri && cargo test
cd src-tauri && cargo build --release
DSH_LITE_COMMAND='dsh web --port 0 --no-open' ./scripts/run-shell-test.sh
./scripts/run-test.sh
```

The shell test uses isolated `.test-*` directories. Both test scripts require
a working DSH CLI (`dsh`) and may need a display/session bus. Do not test
against the user's real `~/.dsh` unless explicitly asked.

When testing settings or overlay changes, a small local loopback test page can
inspect the injected overlay, invoke the documented `lite_*` commands, and
verify the config file. Report which checks were actually run.

## Releases

- Bump `version` in `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json`,
  and `APP_BUILD` in `src-tauri/src/main.rs`, before tagging.
- Pushing a `v<version>` tag runs `.github/workflows/release.yml`, which builds
  the Linux client, writes `latest.json` with the matching build number and
  binary SHA-256, and publishes both as GitHub release assets.
- The repository update source is
  `https://github.com/earlcheungl/edsh/releases/latest/download/latest.json`.

## Repository rules

- Use Conventional Commits. Keep titles short and explain the reason in the
  body (wrap at 75 columns). Add an AI co-author trailer only when an AI
  actually contributed, using the runtime-provided model identity.
- Do not commit build outputs, downloaded references, logs, local toolchains,
  or test homes; these are covered by `.gitignore`.
- Never commit tokens, cookies, credentials, browser data, or user paths.
- Do not rewrite history that has already been pushed.
- Keep the README user-facing: final architecture, setup, behavior, and known
  limits. Put development-only details here, not in README.
- Preserve the MIT license and the upstream notice in `THIRD_PARTY_NOTICES.md`.
