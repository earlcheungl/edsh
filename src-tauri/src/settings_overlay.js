(function () {
  if (window.__dshLiteOverlayInstalled) return;
  window.__dshLiteOverlayInstalled = true;

  const DOWNLOAD_FINISHED_EVENT = "dsh-lite-download-finished";
  const UPDATE_EVENT = "dsh-lite-update";
  const THEME_EVENT = "dsh-lite-theme";

  const OVERLAY_THEME = {
    dark: {
      "panel-bg": "#1b1b1f",
      fg: "#e8e8ea",
      label: "#c9c9d1",
      muted: "#a9a9b3",
      border: "#3a3a42",
      "input-bg": "#111114",
      "subtle-bg": "#151518",
      "button-bg": "#26262c",
      "button-fg": "#eee",
      accent: "#4d5bd8",
      "accent-strong": "#3a46b8",
      "danger-bg": "#5a2a2a",
      "danger-border": "#7a3a3a",
      error: "#e08a8a",
      warning: "#e0b060",
      scrim: "rgba(0,0,0,.55)",
      "panel-shadow": "rgba(0,0,0,.5)",
      "toast-shadow": "rgba(0,0,0,.45)",
      "control-bg": "rgba(20,20,24,.82)",
      "control-border": "rgba(255,255,255,.25)",
      "control-ring": "rgba(20,20,24,.9)",
      "control-shadow": "rgba(0,0,0,.35)",
    },
    light: {
      "panel-bg": "#ffffff",
      fg: "#1c1c1f",
      label: "#3a3a42",
      muted: "#6b6b76",
      border: "#d9d9e0",
      "input-bg": "#ffffff",
      "subtle-bg": "#f2f2f5",
      "button-bg": "#f0f0f3",
      "button-fg": "#1c1c1f",
      accent: "#4d5bd8",
      "accent-strong": "#3a46b8",
      "danger-bg": "#b44141",
      "danger-border": "#9c3535",
      error: "#b42318",
      warning: "#8a5a00",
      scrim: "rgba(0,0,0,.35)",
      "panel-shadow": "rgba(0,0,0,.22)",
      "toast-shadow": "rgba(0,0,0,.18)",
      "control-bg": "rgba(255,255,255,.86)",
      "control-border": "rgba(0,0,0,.18)",
      "control-ring": "rgba(255,255,255,.9)",
      "control-shadow": "rgba(0,0,0,.16)",
    },
  };

  function applyOverlayTheme(host, light) {
    const palette = light ? OVERLAY_THEME.light : OVERLAY_THEME.dark;
    host.style.setProperty("color-scheme", light ? "light" : "dark");
    for (const name of Object.keys(palette)) {
      host.style.setProperty("--dsh-lite-" + name, palette[name]);
    }
  }

  const STRINGS = {
    zh: {
      panelTitle: "DSH Lite 外壳设置",
      settingsTooltip: "DSH Lite 外壳设置",
      source: "当前来源：{source} ｜ 配置文件：{path}",
      sourceEnvNote: " ｜ 注意：环境变量 DSH_LITE_COMMAND 优先级更高，保存后需取消该变量才不会覆盖",
      sourceLoading: "正在读取…",
      sourceError: "无法读取设置：",
      commandLabel: "启动命令（留空 = 使用默认命令）",
      proxyLabel: "HTTP 代理（可选，例如 http://127.0.0.1:7890；留空 = 关闭）",
      notifyLabel: "网页通知",
      notifyHint: "允许页面通过 window.dshShell.notify() 弹出系统通知。点击通知会回到窗口并回调页面。",
      languageLabel: "语言",
      languageSystem: "跟随系统",
      languageZh: "中文",
      languageEn: "English",
      themeLabel: "主题",
      themeSystem: "跟随系统",
      themeLight: "浅色",
      themeDark: "深色",
      permissionDenied: "系统已拒绝通知权限，请在系统设置中允许 DSH Lite 发送通知后再试。",
      permissionPrompt: "首次发送通知时系统会询问权限。",
      commandHint: "命令通过登录 shell 运行；必须输出形如 dsh web: http://127.0.0.1:PORT/?token=... 的就绪行。",
      defaultCommandHint: "默认命令：\n{default}\n\n命令通过登录 shell 运行；必须输出形如 dsh web: http://127.0.0.1:PORT/?token=... 的就绪行。\n留空保存 = 恢复默认。",
      testNotify: "发送测试通知",
      close: "关闭",
      save: "保存",
      restart: "保存并重启外壳",
      quit: "退出 DSH Lite",
      statusSaving: "保存中…",
      statusSaved: "已保存；重启外壳后生效（或点“保存并重启外壳”）。",
      statusSaveFailed: "保存失败：",
      statusRestarting: "保存并重启中（会停止当前 DSH 进程）…",
      statusRestartFailed: "重启失败：",
      statusQuitFailed: "退出失败：",
      statusNotifyOff: "网页通知已关闭，请先开启「网页通知」。",
      statusNotifySent: "测试通知已发送；点击通知横幅可回到窗口。",
      statusNotifyFailed: "通知失败：",
      statusNotifyEnabling: "正在开启网页通知…",
      statusNotifyDisabling: "正在关闭网页通知…",
      statusNotifyOn: "网页通知已开启",
      statusNotifyOffState: "网页通知已关闭",
      statusNotifyToggleFailed: "切换网页通知失败：",
      lanLabel: "局域网分享",
      lanHint: "开启后 DSH 会绑定当前局域网 IPv4，同一 Wi-Fi 下的设备可用链接或二维码访问。切换会自动重启 DSH，正在运行的任务会中断。",
      lanHintExternal: "开启后 DSH 会在下次启动时绑定当前局域网 IPv4；插件/直启模式依赖已安装的 dsh-lite-shell 插件，保存设置后需重启 DSH（重新运行 dsh web）才会生效。",
      lanOnlyShellFirst: "局域网分享仅在 shell-first 模式可用。",
      lanRestartDsh: "局域网分享设置已保存；请重启 DSH（重新运行 dsh web）后生效。",
      lanUnavailable: "未找到可用的局域网 IPv4 地址。",
      lanCommandMissing: "当前启动命令不会接收局域网参数；请使用默认命令，或在命令中引用 $DSH_LITE_WEB_ARGS。",
      lanActive: "局域网分享已开启",
      lanUrlLabel: "分享链接（含访问令牌）",
      lanQrAlt: "局域网分享二维码",
      lanNote: "链接包含访问令牌，请只分享给你信任的人和网络。",
      copyLink: "复制链接",
      copied: "已复制",
      copyFailed: "复制失败，请手动选择链接复制",
      statusLanRestarting: "正在重启以应用局域网分享…",
      statusLanEnabled: "局域网分享已开启；正在重启并重新绑定 DSH…",
      statusLanDisabled: "局域网分享已关闭；正在重启并恢复回环监听…",
      statusLanSaved: "局域网分享设置已保存",
      statusLanFailed: "切换局域网分享失败：",
      statusLanRestartFailed: "局域网分享已保存，但重启失败：",
      statusLanExternalEnabled: "局域网分享已开启；请重启 DSH（重新运行 dsh web）后生效",
      statusLanExternalDisabled: "局域网分享已关闭；请重启 DSH（重新运行 dsh web）后恢复回环监听",
      statusLanguageChanging: "正在切换语言…",
      statusLanguageChanged: "语言已切换",
      statusLanguageFailed: "切换语言失败：",
      statusThemeChanging: "正在切换主题…",
      statusThemeChanged: "主题已切换",
      statusThemeFailed: "切换主题失败：",
      clipboardNoImage: "剪贴板中没有可粘贴的图片",
      clipboardPasteFailed: "粘贴图片失败：",
      downloadComplete: "下载完成",
      downloadCompleteName: "下载完成：{name}",
      downloadFailed: "下载失败",
      revealInFolder: "在文件夹中显示",
      cannotOpenFolder: "无法打开文件夹：",
      updateSection: "应用更新",
      updateCurrent: "当前版本：{version}（build {build}）",
      updateSource: "更新源：{url}",
      updateSourceNone: "更新源：已关闭（配置 updateUrl 为空）",
      checkUpdate: "检查更新",
      downloadUpdate: "下载更新",
      installUpdate: "安装并重启",
      updateChecking: "正在检查更新…",
      updateUpToDate: "已是最新版本",
      updateAvailable: "发现新版本 {version}",
      updateDownloading: "正在下载更新…",
      updateDownloadingPercent: "正在下载更新… {percent}%",
      updateReady: "更新已下载且校验通过，可以安装",
      updateInstalling: "正在安装更新并重启…",
      updateError: "更新失败：",
      updateNotConfigured: "更新检查已关闭",
      updateBadge: "有可用更新",
      splashStarting: "正在启动 DeepSeek Harness…\n首次运行可能需要通过 npm 下载 DSH（可能需要几分钟）。",
    },
    en: {
      panelTitle: "DSH Lite shell settings",
      settingsTooltip: "DSH Lite shell settings",
      source: "Source: {source} | Config file: {path}",
      sourceEnvNote: " | Note: DSH_LITE_COMMAND takes precedence; unset it for saved values to apply",
      sourceLoading: "Loading…",
      sourceError: "Cannot load settings: ",
      commandLabel: "Launch command (empty = default)",
      proxyLabel: "HTTP proxy (optional, e.g. http://127.0.0.1:7890; empty = off)",
      notifyLabel: "Web notifications",
      notifyHint: "Allow pages to send system notifications through window.dshShell.notify(). Clicking a notification returns to this window and calls back into the page.",
      languageLabel: "Language",
      languageSystem: "Follow system",
      languageZh: "中文",
      languageEn: "English",
      themeLabel: "Theme",
      themeSystem: "Follow system",
      themeLight: "Light",
      themeDark: "Dark",
      permissionDenied: "System notification permission is denied. Allow DSH Lite to send notifications in system settings and try again.",
      permissionPrompt: "The system asks for permission the first time a notification is sent.",
      commandHint: "The command runs through a login shell and must print a ready line like dsh web: http://127.0.0.1:PORT/?token=...",
      defaultCommandHint: "Default command:\n{default}\n\nThe command runs through a login shell and must print a ready line like dsh web: http://127.0.0.1:PORT/?token=...\nSaving an empty command restores the default.",
      testNotify: "Send test notification",
      close: "Close",
      save: "Save",
      restart: "Save and restart shell",
      quit: "Quit DSH Lite",
      statusSaving: "Saving…",
      statusSaved: "Saved. Restart the shell to apply (or use “Save and restart shell”).",
      statusSaveFailed: "Save failed: ",
      statusRestarting: "Saving and restarting (stops the current DSH process)…",
      statusRestartFailed: "Restart failed: ",
      statusQuitFailed: "Quit failed: ",
      statusNotifyOff: "Web notifications are off. Enable “Web notifications” first.",
      statusNotifySent: "Test notification sent. Click the banner to return to the window.",
      statusNotifyFailed: "Notification failed: ",
      statusNotifyEnabling: "Enabling web notifications…",
      statusNotifyDisabling: "Disabling web notifications…",
      statusNotifyOn: "Web notifications enabled",
      statusNotifyOffState: "Web notifications disabled",
      statusNotifyToggleFailed: "Failed to change web notifications: ",
      lanLabel: "LAN sharing",
      lanHint: "Binds DSH to the current LAN IPv4 so devices on the same Wi-Fi can open the link or QR code. Toggling restarts DSH and interrupts running tasks.",
      lanHintExternal: "DSH binds the current LAN IPv4 on its next start. Plugin/direct mode relies on the installed dsh-lite-shell plugin; restart DSH (run dsh web again) for the saved setting to take effect.",
      lanOnlyShellFirst: "LAN sharing is only available in shell-first mode.",
      lanRestartDsh: "The LAN sharing setting was saved; restart DSH (run dsh web again) for it to take effect.",
      lanUnavailable: "No usable LAN IPv4 address was found.",
      lanCommandMissing: "The launch command does not accept LAN arguments; use the default command or reference $DSH_LITE_WEB_ARGS in it.",
      lanActive: "LAN sharing is on",
      lanUrlLabel: "Share link (contains an access token)",
      lanQrAlt: "LAN sharing QR code",
      lanNote: "The link contains an access token; share it only with people and networks you trust.",
      copyLink: "Copy link",
      copied: "Copied",
      copyFailed: "Copy failed; select the link and copy it manually",
      statusLanRestarting: "Restarting to apply LAN sharing…",
      statusLanEnabled: "LAN sharing enabled; restarting and rebinding DSH…",
      statusLanDisabled: "LAN sharing disabled; restarting and returning to loopback…",
      statusLanSaved: "LAN sharing setting saved",
      statusLanFailed: "Failed to change LAN sharing: ",
      statusLanRestartFailed: "LAN sharing saved, but restart failed: ",
      statusLanExternalEnabled: "LAN sharing enabled; restart DSH (run dsh web again) for it to take effect",
      statusLanExternalDisabled: "LAN sharing disabled; restart DSH (run dsh web again) to return to loopback",
      statusLanguageChanging: "Changing language…",
      statusLanguageChanged: "Language changed",
      statusLanguageFailed: "Failed to change language: ",
      statusThemeChanging: "Changing theme…",
      statusThemeChanged: "Theme changed",
      statusThemeFailed: "Failed to change theme: ",
      clipboardNoImage: "No image found on the clipboard",
      clipboardPasteFailed: "Could not paste the clipboard image: ",
      downloadComplete: "Download complete",
      downloadCompleteName: "Download complete: {name}",
      downloadFailed: "Download failed",
      revealInFolder: "Show in folder",
      cannotOpenFolder: "Cannot open folder: ",
      updateSection: "Application update",
      updateCurrent: "Current version: {version} (build {build})",
      updateSource: "Update source: {url}",
      updateSourceNone: "Update source: disabled (config updateUrl is empty)",
      checkUpdate: "Check for updates",
      downloadUpdate: "Download update",
      installUpdate: "Install and restart",
      updateChecking: "Checking for updates…",
      updateUpToDate: "You are up to date",
      updateAvailable: "New version {version} is available",
      updateDownloading: "Downloading update…",
      updateDownloadingPercent: "Downloading update… {percent}%",
      updateReady: "Update downloaded and verified; ready to install",
      updateInstalling: "Installing update and restarting…",
      updateError: "Update failed: ",
      updateNotConfigured: "Update checks are disabled",
      updateBadge: "Update available",
      splashStarting: "Starting the harness…\nFirst run may resolve/download DSH via npm (this can take several minutes).",
    },
  };

  function initialLanguage() {
    const language = String((navigator && navigator.language) || "").toLowerCase();
    return language.indexOf("zh") === 0 ? "zh" : "en";
  }

  function normalizeTheme(value) {
    return value === "light" || value === "dark" ? value : "system";
  }

  let currentLanguage = initialLanguage();
  let currentThemeSetting = normalizeTheme(window.__DSH_LITE_THEME_SETTING__);
  let refreshChrome = function () {};
  let latestUpdateInfo = null;
  let activeUpdateRenderer = null;
  let updateBadge = null;
  let overlayHost = null;
  let overlayRoot = null;
  const overlayThemeMedia = window.matchMedia("(prefers-color-scheme: light)");

  function overlayShouldUseLightTheme() {
    if (currentThemeSetting === "light") return true;
    if (currentThemeSetting === "dark") return false;
    return overlayThemeMedia.matches;
  }

  function syncOverlayTheme() {
    if (overlayHost) applyOverlayTheme(overlayHost, overlayShouldUseLightTheme());
  }

  function applyThemeSetting(value) {
    currentThemeSetting = normalizeTheme(value);
    window.__DSH_LITE_THEME_SETTING__ = currentThemeSetting;
    syncOverlayTheme();
    for (const applyPageTheme of [window.__dshLitePageThemeApply, window.__dshLiteApplyTheme]) {
      if (typeof applyPageTheme !== "function") continue;
      try {
        applyPageTheme();
      } catch (_error) {
        // best-effort sync of shell surfaces on the current document
      }
    }
  }

  function jumpToNotificationSession(sessionId) {
    const id = String(sessionId || "").trim();
    if (!id) return;
    const key = "session:" + id;
    const findRow = () => {
      for (const row of Array.from(document.querySelectorAll("[data-row-key]"))) {
        if (row.getAttribute("data-row-key") === key) return row;
      }
      return null;
    };
    const activate = () => {
      const row = findRow();
      if (!row) return false;
      try {
        row.scrollIntoView({ block: "center" });
      } catch (_error) {
        // best-effort scroll into the visible session list
      }
      if (typeof row.click === "function") {
        row.click();
      } else {
        row.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
      }
      return true;
    };
    if (activate()) return;
    // The sidebar rows unmount while it is collapsed. Expand it through the
    // sidebar's own controls and wait for the session list to render.
    if (!document.querySelector("[data-sidebar-scrollport]")) {
      const opener = document.querySelector("[data-sidebar-opener], [data-sidebar-toggle]");
      if (opener && typeof opener.click === "function") opener.click();
    }
    let finished = false;
    let observer = null;
    let timer = null;
    const cleanup = () => {
      finished = true;
      if (observer) observer.disconnect();
      if (timer !== null) clearTimeout(timer);
    };
    observer = new MutationObserver(() => {
      if (!finished && activate()) cleanup();
    });
    observer.observe(document.documentElement, { childList: true, subtree: true });
    timer = setTimeout(cleanup, 6000);
  }

  function handleUpdateInfo(info) {
    if (!info || typeof info !== "object") return;
    latestUpdateInfo = info;
    if (updateBadge) {
      updateBadge.style.display = info.available || info.ready ? "block" : "none";
    }
    if (activeUpdateRenderer) activeUpdateRenderer(info);
  }

  function t(key, values) {
    const table = STRINGS[currentLanguage] || STRINGS.en;
    const fallback = STRINGS.en;
    const template = table[key] !== undefined ? table[key] : fallback[key] !== undefined ? fallback[key] : key;
    if (!values) return template;
    return template.replace(/\{(\w+)\}/g, function (match, name) {
      return Object.prototype.hasOwnProperty.call(values, name) ? String(values[name]) : match;
    });
  }

  function applyEffectiveLanguage(language) {
    const next = language === "zh" ? "zh" : "en";
    if (next === currentLanguage) return false;
    currentLanguage = next;
    return true;
  }

  function copyToClipboard(text) {
    function fallback() {
      const area = document.createElement("textarea");
      area.value = text;
      area.setAttribute("readonly", "");
      area.style.cssText = "position:fixed;left:-9999px;top:0;opacity:0;";
      document.body.appendChild(area);
      area.select();
      let copied = false;
      try {
        copied = document.execCommand("copy");
      } catch (_error) {
        copied = false;
      }
      area.remove();
      return copied ? Promise.resolve(true) : Promise.reject(new Error("copy failed"));
    }
    if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
      return navigator.clipboard.writeText(text).then(() => true).catch(fallback);
    }
    return fallback();
  }

  function invoke(command, args) {
    const api = window.__TAURI__ && window.__TAURI__.core;
    if (api && typeof api.invoke === "function") return api.invoke(command, args);
    const internals = window.__TAURI_INTERNALS__;
    if (internals && typeof internals.invoke === "function") return internals.invoke(command, args);
    return Promise.reject(new Error("Tauri IPC is unavailable"));
  }

  const notificationClickHandlers = new Set();

  try {
    window.dshShell = Object.assign(window.dshShell || {}, {
      notify: function (title, body, options) {
        const args = {
          title: title == null ? "DeepSeek Harness" : String(title),
          body: body == null ? "" : String(body),
        };
        if (options && options.sessionId != null && String(options.sessionId) !== "") {
          args.sessionId = String(options.sessionId);
        }
        return invoke("lite_notify", args);
      },
      onNotificationClick: function (handler) {
        if (typeof handler !== "function") return function () {};
        notificationClickHandlers.add(handler);
        return function () {
          notificationClickHandlers.delete(handler);
        };
      },
      __dshNotifyClick: function (payload) {
        const detail = {
          sessionId: payload && payload.sessionId != null ? String(payload.sessionId) : null,
          title: payload && payload.title != null ? String(payload.title) : "",
          body: payload && payload.body != null ? String(payload.body) : "",
        };
        try {
          window.dispatchEvent(new CustomEvent("dshshell:notification-click", { detail: detail }));
        } catch (_error) {
          // best-effort DOM event for pages that prefer it
        }
        for (const handler of Array.from(notificationClickHandlers)) {
          try {
            handler(detail);
          } catch (error) {
            console.error("dsh shell notification click handler failed", error);
          }
        }
      },
    });
  } catch (_error) {
    // best-effort page notification bridge
  }

  try {
    window.addEventListener("dshshell:notification-click", (event) => {
      const detail = event && event.detail;
      if (detail && detail.sessionId) jumpToNotificationSession(detail.sessionId);
    });
  } catch (_error) {
    // best-effort navigation to the notification's session
  }

  function el(tag, style, text) {
    const node = document.createElement(tag);
    if (style) node.style.cssText = style;
    if (text !== undefined) node.textContent = text;
    return node;
  }

  function showDownloadToast(root, payload) {
    if (!payload || typeof payload !== "object") return;
    const existing = root.querySelector(".dsh-lite-download-toast");
    if (existing) existing.remove();

    const success = Boolean(payload.success);
    const name = success && payload.name != null ? String(payload.name) : "";
    const path = success && payload.path != null ? String(payload.path) : "";

    const toast = el(
      "div",
      "position:fixed;top:12px;left:50%;transform:translateX(-50%);z-index:2147483646;max-width:min(720px,92vw);box-sizing:border-box;padding:10px 12px;border:1px solid var(--dsh-lite-border);border-radius:10px;background:var(--dsh-lite-panel-bg);color:var(--dsh-lite-fg);box-shadow:0 6px 24px var(--dsh-lite-toast-shadow);font:13px system-ui,sans-serif;display:flex;gap:10px;align-items:center;",
    );
    toast.className = "dsh-lite-download-toast";

    const text = el("div", "min-width:0;flex:1;overflow-wrap:anywhere;");
    if (success) {
      text.appendChild(
        el("div", "font-weight:600;", name ? t("downloadCompleteName", { name: name }) : t("downloadComplete")),
      );
      if (path) {
        text.appendChild(el("div", "margin-top:2px;color:var(--dsh-lite-muted);font-size:12px;", path));
      }
    } else {
      text.appendChild(el("div", "font-weight:600;", t("downloadFailed")));
      if (name) {
        text.appendChild(el("div", "margin-top:2px;color:var(--dsh-lite-muted);font-size:12px;", name));
      }
    }

    const actions = el("div", "display:flex;gap:6px;flex-shrink:0;");
    if (success) {
      const reveal = el(
        "button",
        "cursor:pointer;border:1px solid var(--dsh-lite-border);border-radius:8px;padding:6px 10px;background:var(--dsh-lite-button-bg);color:var(--dsh-lite-button-fg);",
        t("revealInFolder"),
      );
      reveal.addEventListener("click", () => {
        invoke("lite_reveal_last_download")
          .then(() => {
            toast.remove();
          })
          .catch((error) => {
            text.appendChild(
              el("div", "margin-top:4px;color:var(--dsh-lite-error);font-size:12px;", t("cannotOpenFolder") + error),
            );
          });
      });
      actions.appendChild(reveal);
    }
    const close = el(
      "button",
      "cursor:pointer;border:1px solid var(--dsh-lite-border);border-radius:8px;padding:6px 10px;background:var(--dsh-lite-button-bg);color:var(--dsh-lite-button-fg);",
      t("close"),
    );
    close.addEventListener("click", () => toast.remove());
    actions.appendChild(close);

    toast.appendChild(text);
    toast.appendChild(actions);
    root.appendChild(toast);
    setTimeout(() => {
      if (toast.isConnected) toast.remove();
    }, success ? 12000 : 20000);
  }

  function showTransientToast(message) {
    if (!overlayRoot || !message) return;
    const existing = overlayRoot.querySelector(".dsh-lite-transient-toast");
    if (existing) existing.remove();
    const toast = el(
      "div",
      "position:fixed;top:12px;left:50%;transform:translateX(-50%);z-index:2147483646;max-width:min(620px,90vw);box-sizing:border-box;padding:10px 12px;border:1px solid var(--dsh-lite-border);border-radius:10px;background:var(--dsh-lite-panel-bg);color:var(--dsh-lite-fg);box-shadow:0 6px 24px var(--dsh-lite-toast-shadow);font:13px system-ui,sans-serif;white-space:pre-wrap;",
      message,
    );
    toast.className = "dsh-lite-transient-toast";
    overlayRoot.appendChild(toast);
    setTimeout(() => {
      if (toast.isConnected) toast.remove();
    }, 4000);
  }

  function clipboardHasFileItem(transfer) {
    for (const item of Array.from(transfer.items || [])) {
      if (item.kind === "file") return true;
    }
    return false;
  }

  function clipboardPlainLooksLikeImagePaths(text) {
    const lines = String(text || "")
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter((line) => line !== "");
    if (lines.length === 0) return false;
    return lines.every(
      (line) =>
        /^(file:\/\/|\/|[A-Za-z]:[\\/])/i.test(line) &&
        /\.(png|jpe?g|gif|webp|jfif)$/i.test(line),
    );
  }

  function clipboardHasFileData(transfer) {
    for (const item of Array.from(transfer.items || [])) {
      const type = String(item.type || "").toLowerCase();
      if (type === "text/uri-list" || type === "files" || type.includes("gnome-copied-files")) {
        return true;
      }
    }
    for (const type of Array.from(transfer.types || [])) {
      const lower = String(type || "").toLowerCase();
      if (lower === "text/uri-list" || lower === "files" || lower.includes("gnome-copied-files")) {
        return true;
      }
    }
    if (String(transfer.getData("text/uri-list") || "").includes("file://")) return true;
    return clipboardPlainLooksLikeImagePaths(transfer.getData("text/plain"));
  }

  function clipboardShouldReadImages(transfer) {
    if (!transfer || clipboardHasFileItem(transfer)) return false;
    if (clipboardHasFileData(transfer)) return true;
    for (const item of Array.from(transfer.items || [])) {
      if (item.kind === "string" && String(item.type || "").indexOf("image/") === 0) return true;
    }
    for (const type of Array.from(transfer.types || [])) {
      if (type === "Files" || String(type).indexOf("image/") === 0) return true;
    }
    return transfer.getData("text/plain") === "" && transfer.getData("text/html") === "";
  }

  function dispatchSyntheticPaste(target, transfer) {
    const node = target && target.isConnected ? target : document.activeElement || document.body;
    if (!node) return;
    let event;
    try {
      event = new ClipboardEvent("paste", {
        bubbles: true,
        cancelable: true,
        clipboardData: transfer,
      });
    } catch (_error) {
      event = new Event("paste", { bubbles: true, cancelable: true });
    }
    if (!event.clipboardData) {
      try {
        Object.defineProperty(event, "clipboardData", { value: transfer });
      } catch (_error) {
        return;
      }
    }
    node.dispatchEvent(event);
  }

  function pasteTextFallback(target, text, html) {
    if (!text && !html) return false;
    const node = target && target.isConnected ? target : document.activeElement;
    const tag = node && node.tagName ? node.tagName : "";
    if ((tag === "INPUT" || tag === "TEXTAREA") && typeof node.value === "string") {
      if (text) {
        node.focus();
        try {
          document.execCommand("insertText", false, text);
        } catch (_error) {
          // best-effort fallback for a native text control
        }
      }
      return true;
    }
    let transfer;
    try {
      transfer = new DataTransfer();
    } catch (_error) {
      return false;
    }
    if (html) transfer.setData("text/html", html);
    if (text) transfer.setData("text/plain", text);
    dispatchSyntheticPaste(node, transfer);
    return true;
  }

  function dispatchImagesPaste(target, images, text, html) {
    if (!Array.isArray(images) || images.length === 0) return false;
    let transfer;
    try {
      transfer = new DataTransfer();
    } catch (_error) {
      return false;
    }
    let added = 0;
    for (const image of images.slice(0, 20)) {
      if (!image || typeof image.data !== "string") continue;
      let binary;
      try {
        binary = atob(image.data);
      } catch (_error) {
        continue;
      }
      const bytes = new Uint8Array(binary.length);
      for (let index = 0; index < binary.length; index += 1) {
        bytes[index] = binary.charCodeAt(index);
      }
      const file = new File([bytes], String(image.name || "clipboard.png"), {
        type: String(image.media_type || "image/png"),
      });
      try {
        transfer.items.add(file);
        added += 1;
      } catch (_error) {
        // skip a malformed clipboard entry and keep the rest
      }
    }
    if (added === 0) return false;
    if (html) transfer.setData("text/html", html);
    if (text) transfer.setData("text/plain", text);
    dispatchSyntheticPaste(target, transfer);
    return true;
  }

  function installClipboardImagePaste() {
    if (window.__dshLiteClipboardPasteInstalled) return;
    window.__dshLiteClipboardPasteInstalled = true;
    window.addEventListener(
      "paste",
      (event) => {
        const transfer = event.clipboardData;
        if (!clipboardShouldReadImages(transfer)) return;
        event.preventDefault();
        event.stopImmediatePropagation();
        const target = event.target;
        const text = transfer.getData("text/plain");
        const html = transfer.getData("text/html");
        invoke("lite_read_clipboard_images")
          .then((images) => {
            if (dispatchImagesPaste(target, images, text, html)) return;
            if (pasteTextFallback(target, text, html)) return;
            showTransientToast(t("clipboardNoImage"));
          })
          .catch((error) => {
            if (pasteTextFallback(target, text, html)) return;
            showTransientToast(t("clipboardPasteFailed") + error);
          });
      },
      true,
    );
  }

  function listenToEvent(eventName, handler, attempt) {
    const api = window.__TAURI__ && window.__TAURI__.event;
    if (api && typeof api.listen === "function") {
      try {
        const pending = api.listen(eventName, (event) => handler(event && event.payload));
        if (pending && typeof pending.catch === "function") {
          pending.catch((error) => console.error("dsh shell event listener failed", error));
        }
      } catch (error) {
        console.error("dsh shell event listener failed", error);
      }
      return;
    }
    // The Tauri event API may not be exposed yet when an early
    // initialization script runs; retry briefly instead of giving up.
    if ((attempt || 0) < 20) {
      setTimeout(() => listenToEvent(eventName, handler, (attempt || 0) + 1), 250);
    }
  }

  function notificationPermissionHint(info) {
    if (info.notification_permission === "denied") return t("permissionDenied");
    if (
      info.notification_permission === "prompt" ||
      info.notification_permission === "prompt-with-rationale"
    ) {
      return t("permissionPrompt");
    }
    return "";
  }

  function localizeSplash() {
    const status = document.getElementById("status");
    if (!status) return;
    if (status.textContent.indexOf("Starting the harness") !== -1) {
      status.textContent = t("splashStarting");
    }
  }

  function openPanel(host, root) {
    if (root.querySelector(".dsh-lite-panel")) return;

    const overlay = el(
      "div",
      "position:fixed;inset:0;z-index:2147483647;background:var(--dsh-lite-scrim);display:flex;align-items:center;justify-content:center;",
    );
    const panel = el(
      "div",
      "width:min(760px,92vw);max-height:86vh;overflow:auto;box-sizing:border-box;padding:18px;border:1px solid var(--dsh-lite-border);border-radius:12px;background:var(--dsh-lite-panel-bg);color:var(--dsh-lite-fg);box-shadow:0 10px 40px var(--dsh-lite-panel-shadow);font:14px system-ui,sans-serif;",
    );
    panel.className = "dsh-lite-panel";
    overlay.appendChild(panel);

    const title = el("h2", "margin:0 0 10px;font-size:17px;");
    const source = el("div", "margin:0 0 8px;font-size:12px;color:var(--dsh-lite-muted);");
    const label = el("label", "display:block;margin:8px 0 4px;font-size:13px;color:var(--dsh-lite-label);");
    const textarea = el(
      "textarea",
      "width:100%;box-sizing:border-box;min-height:120px;padding:10px;border:1px solid var(--dsh-lite-border);border-radius:8px;background:var(--dsh-lite-input-bg);color:var(--dsh-lite-button-fg);font:12px ui-monospace,monospace;resize:vertical;",
    );
    textarea.spellcheck = false;
    const proxyLabel = el("label", "display:block;margin:10px 0 4px;font-size:13px;color:var(--dsh-lite-label);");
    const proxyInput = el(
      "input",
      "width:100%;box-sizing:border-box;padding:8px 10px;border:1px solid var(--dsh-lite-border);border-radius:8px;background:var(--dsh-lite-input-bg);color:var(--dsh-lite-button-fg);font:13px ui-monospace,monospace;",
    );
    proxyInput.type = "text";
    proxyInput.placeholder = "http://127.0.0.1:7890";

    const languageRow = el(
      "label",
      "display:flex;gap:8px;align-items:center;margin:10px 0 4px;font-size:13px;color:var(--dsh-lite-label);",
    );
    const languageLabel = el("span", "", "");
    const languageSelect = el(
      "select",
      "cursor:pointer;border:1px solid var(--dsh-lite-border);border-radius:8px;padding:6px 8px;background:var(--dsh-lite-input-bg);color:var(--dsh-lite-button-fg);font:13px system-ui,sans-serif;",
    );
    for (const value of ["system", "zh", "en"]) {
      const option = document.createElement("option");
      option.value = value;
      languageSelect.appendChild(option);
    }
    languageRow.appendChild(languageLabel);
    languageRow.appendChild(languageSelect);

    const themeRow = el(
      "label",
      "display:flex;gap:8px;align-items:center;margin:10px 0 4px;font-size:13px;color:var(--dsh-lite-label);",
    );
    const themeLabel = el("span", "", "");
    const themeSelect = el(
      "select",
      "cursor:pointer;border:1px solid var(--dsh-lite-border);border-radius:8px;padding:6px 8px;background:var(--dsh-lite-input-bg);color:var(--dsh-lite-button-fg);font:13px system-ui,sans-serif;",
    );
    for (const value of ["system", "light", "dark"]) {
      const option = document.createElement("option");
      option.value = value;
      themeSelect.appendChild(option);
    }
    themeRow.appendChild(themeLabel);
    themeRow.appendChild(themeSelect);

    const notifyRow = el(
      "label",
      "display:flex;gap:8px;align-items:flex-start;margin:12px 0 4px;font-size:13px;color:var(--dsh-lite-label);cursor:pointer;",
    );
    const notifyInput = el("input", "margin:2px 0 0;accent-color:var(--dsh-lite-accent);");
    notifyInput.type = "checkbox";
    const notifyText = el("span", "", "");
    notifyRow.appendChild(notifyInput);
    notifyRow.appendChild(notifyText);
    const notifyHint = el("div", "margin:0 0 4px;font-size:12px;color:var(--dsh-lite-muted);white-space:pre-wrap;");
    const permissionHint = el("div", "margin:0 0 10px;font-size:12px;color:var(--dsh-lite-warning);white-space:pre-wrap;");

    const lanRow = el(
      "label",
      "display:flex;gap:8px;align-items:flex-start;margin:12px 0 4px;font-size:13px;color:var(--dsh-lite-label);cursor:pointer;",
    );
    const lanInput = el("input", "margin:2px 0 0;accent-color:var(--dsh-lite-accent);");
    lanInput.type = "checkbox";
    const lanText = el("span", "", "");
    lanRow.appendChild(lanInput);
    lanRow.appendChild(lanText);
    const lanHint = el("div", "margin:0 0 4px;font-size:12px;color:var(--dsh-lite-muted);white-space:pre-wrap;");
    const lanWarning = el("div", "margin:0 0 6px;font-size:12px;color:var(--dsh-lite-warning);white-space:pre-wrap;display:none;");
    const lanShareBox = el(
      "div",
      "margin:6px 0 10px;padding:10px;border:1px solid var(--dsh-lite-border);border-radius:8px;background:var(--dsh-lite-subtle-bg);display:none;",
    );
    const lanActiveText = el("div", "margin:0 0 8px;font-size:13px;color:var(--dsh-lite-label);font-weight:600;");
    const lanQr = el(
      "img",
      "display:block;width:180px;height:180px;margin:0 auto 8px;background:#fff;border-radius:4px;padding:4px;",
    );
    const lanUrlLabel = el("div", "margin:0 0 4px;font-size:12px;color:var(--dsh-lite-muted);");
    const lanUrlInput = el(
      "input",
      "width:100%;box-sizing:border-box;padding:6px 8px;border:1px solid var(--dsh-lite-border);border-radius:6px;background:var(--dsh-lite-input-bg);color:var(--dsh-lite-button-fg);font:11px ui-monospace,monospace;",
    );
    lanUrlInput.type = "text";
    lanUrlInput.readOnly = true;
    const lanCopyRow = el("div", "display:flex;gap:8px;align-items:center;margin-top:8px;");
    const lanCopyBtn = el(
      "button",
      "cursor:pointer;border:1px solid var(--dsh-lite-border);border-radius:8px;padding:6px 10px;background:var(--dsh-lite-button-bg);color:var(--dsh-lite-button-fg);",
    );
    const lanNote = el("div", "margin-top:8px;font-size:12px;color:var(--dsh-lite-muted);white-space:pre-wrap;");
    lanCopyRow.appendChild(lanCopyBtn);
    lanShareBox.appendChild(lanActiveText);
    lanShareBox.appendChild(lanQr);
    lanShareBox.appendChild(lanUrlLabel);
    lanShareBox.appendChild(lanUrlInput);
    lanShareBox.appendChild(lanCopyRow);
    lanShareBox.appendChild(lanNote);

    const hint = el("div", "margin:6px 0 10px;font-size:12px;color:var(--dsh-lite-muted);white-space:pre-wrap;");
    const buttons = el("div", "display:flex;gap:8px;flex-wrap:wrap;justify-content:flex-end;");
    const testNotifyBtn = el(
      "button",
      "cursor:pointer;border:1px solid var(--dsh-lite-border);border-radius:8px;padding:8px 14px;background:var(--dsh-lite-button-bg);color:var(--dsh-lite-button-fg);",
    );
    const closeBtn = el(
      "button",
      "cursor:pointer;border:1px solid var(--dsh-lite-border);border-radius:8px;padding:8px 14px;background:var(--dsh-lite-button-bg);color:var(--dsh-lite-button-fg);",
    );
    const saveBtn = el(
      "button",
      "cursor:pointer;border:1px solid var(--dsh-lite-border);border-radius:8px;padding:8px 14px;background:var(--dsh-lite-button-bg);color:var(--dsh-lite-button-fg);",
    );
    const restartBtn = el(
      "button",
      "cursor:pointer;border:1px solid var(--dsh-lite-accent);border-radius:8px;padding:8px 14px;background:var(--dsh-lite-accent-strong);color:#fff;",
    );
    const quitBtn = el(
      "button",
      "cursor:pointer;border:1px solid var(--dsh-lite-danger-border);border-radius:8px;padding:8px 14px;background:var(--dsh-lite-danger-bg);color:#fff;",
    );
    const status = el("div", "margin-top:8px;min-height:16px;font-size:12px;color:var(--dsh-lite-muted);");

    const updateTitle = el("h3", "margin:14px 0 6px;font-size:14px;");
    const updateCurrent = el("div", "font-size:12px;color:var(--dsh-lite-muted);");
    const updateSource = el("div", "font-size:12px;color:var(--dsh-lite-muted);white-space:pre-wrap;word-break:break-all;");
    const updateButtons = el("div", "display:flex;gap:8px;flex-wrap:wrap;margin-top:8px;");
    const checkUpdateBtn = el(
      "button",
      "cursor:pointer;border:1px solid var(--dsh-lite-border);border-radius:8px;padding:8px 14px;background:var(--dsh-lite-button-bg);color:var(--dsh-lite-button-fg);",
    );
    const downloadUpdateBtn = el(
      "button",
      "cursor:pointer;border:1px solid var(--dsh-lite-border);border-radius:8px;padding:8px 14px;background:var(--dsh-lite-button-bg);color:var(--dsh-lite-button-fg);display:none;",
    );
    const installUpdateBtn = el(
      "button",
      "cursor:pointer;border:1px solid var(--dsh-lite-accent);border-radius:8px;padding:8px 14px;background:var(--dsh-lite-accent-strong);color:#fff;display:none;",
    );
    const updateStatus = el("div", "margin-top:6px;font-size:12px;color:var(--dsh-lite-muted);white-space:pre-wrap;");
    const updateNotes = el("div", "margin-top:6px;font-size:12px;color:var(--dsh-lite-label);white-space:pre-wrap;");
    updateButtons.appendChild(checkUpdateBtn);
    updateButtons.appendChild(downloadUpdateBtn);
    updateButtons.appendChild(installUpdateBtn);

    buttons.appendChild(testNotifyBtn);
    buttons.appendChild(closeBtn);
    buttons.appendChild(saveBtn);
    buttons.appendChild(restartBtn);
    buttons.appendChild(quitBtn);
    panel.appendChild(title);
    panel.appendChild(source);
    panel.appendChild(label);
    panel.appendChild(textarea);
    panel.appendChild(proxyLabel);
    panel.appendChild(proxyInput);
    panel.appendChild(languageRow);
    panel.appendChild(themeRow);
    panel.appendChild(notifyRow);
    panel.appendChild(notifyHint);
    panel.appendChild(permissionHint);
    panel.appendChild(hint);
    panel.appendChild(lanRow);
    panel.appendChild(lanHint);
    panel.appendChild(lanWarning);
    panel.appendChild(lanShareBox);
    panel.appendChild(updateTitle);
    panel.appendChild(updateCurrent);
    panel.appendChild(updateSource);
    panel.appendChild(updateButtons);
    panel.appendChild(updateStatus);
    panel.appendChild(updateNotes);
    panel.appendChild(buttons);
    panel.appendChild(status);
    root.appendChild(overlay);

    let lastInfo = null;
    let lastLanInfo = null;
    let currentLanUrl = "";

    function applyTexts(info) {
      title.textContent = t("panelTitle");
      label.textContent = t("commandLabel");
      proxyLabel.textContent = t("proxyLabel");
      languageLabel.textContent = t("languageLabel");
      themeLabel.textContent = t("themeLabel");
      notifyText.textContent = t("notifyLabel");
      notifyHint.textContent = t("notifyHint");
      testNotifyBtn.textContent = t("testNotify");
      closeBtn.textContent = t("close");
      saveBtn.textContent = t("save");
      restartBtn.textContent = t("restart");
      quitBtn.textContent = t("quit");
      lanText.textContent = t("lanLabel");
      lanHint.textContent = t(lastLanInfo && lastLanInfo.external ? "lanHintExternal" : "lanHint");
      lanActiveText.textContent = t("lanActive");
      lanUrlLabel.textContent = t("lanUrlLabel");
      lanCopyBtn.textContent = t("copyLink");
      lanNote.textContent = t("lanNote");
      lanQr.alt = t("lanQrAlt");
      lanQr.title = t("lanQrAlt");
      updateTitle.textContent = t("updateSection");
      checkUpdateBtn.textContent = t("checkUpdate");
      downloadUpdateBtn.textContent = t("downloadUpdate");
      installUpdateBtn.textContent = t("installUpdate");

      const optionLabels = {
        system: t("languageSystem"),
        zh: t("languageZh"),
        en: t("languageEn"),
      };
      for (const option of languageSelect.options) {
        option.textContent = optionLabels[option.value] || option.value;
      }
      const themeOptionLabels = {
        system: t("themeSystem"),
        light: t("themeLight"),
        dark: t("themeDark"),
      };
      for (const option of themeSelect.options) {
        option.textContent = themeOptionLabels[option.value] || option.value;
      }

      if (info) {
        source.textContent =
          t("source", { source: info.source, path: info.config_path }) +
          (info.env_override ? t("sourceEnvNote") : "");
        hint.textContent = t("defaultCommandHint", { default: info.default_command });
        permissionHint.textContent = notificationPermissionHint(info);
      } else if (lastInfo) {
        source.textContent =
          t("source", { source: lastInfo.source, path: lastInfo.config_path }) +
          (lastInfo.env_override ? t("sourceEnvNote") : "");
        hint.textContent = t("defaultCommandHint", { default: lastInfo.default_command });
        permissionHint.textContent = notificationPermissionHint(lastInfo);
      } else {
        source.textContent = t("sourceLoading");
        hint.textContent = t("commandHint");
        permissionHint.textContent = "";
      }
    }

    function renderUpdate(info) {
      if (!info) {
        updateCurrent.textContent = "";
        updateSource.textContent = "";
        updateStatus.textContent = "";
        updateNotes.textContent = "";
        checkUpdateBtn.disabled = true;
        downloadUpdateBtn.style.display = "none";
        installUpdateBtn.style.display = "none";
        return;
      }
      updateCurrent.textContent = t("updateCurrent", {
        version: info.current_version,
        build: info.current_build,
      });
      updateSource.textContent = info.configured
        ? t("updateSource", { url: info.update_url })
        : t("updateSourceNone");
      const busy =
        info.state === "checking" || info.state === "downloading" || info.state === "installing";
      checkUpdateBtn.disabled = busy || !info.configured;
      downloadUpdateBtn.style.display =
        info.available && !info.ready && !busy ? "inline-block" : "none";
      installUpdateBtn.style.display =
        info.ready && info.state !== "installing" ? "inline-block" : "none";
      let status = "";
      if (info.state === "checking") {
        status = t("updateChecking");
      } else if (info.state === "downloading") {
        if (info.total > 0) {
          const percent = Math.min(100, Math.round((info.progress / info.total) * 100));
          status = t("updateDownloadingPercent", { percent: percent });
        } else {
          status = t("updateDownloading");
        }
      } else if (info.state === "installing") {
        status = t("updateInstalling");
      } else if (info.state === "ready") {
        status = t("updateReady");
      } else if (info.state === "available") {
        status = t("updateAvailable", { version: info.latest_version });
      } else if (info.state === "up-to-date") {
        status = t("updateUpToDate");
      } else if (info.state === "error") {
        status = t("updateError") + info.error;
      } else if (!info.configured) {
        status = t("updateNotConfigured");
      }
      updateStatus.textContent = status;
      const notes =
        currentLanguage === "zh"
          ? info.notes
          : info.notes_en && info.notes_en.length
            ? info.notes_en
            : info.notes;
      updateNotes.textContent =
        info.available && notes && notes.length
          ? notes.map((note) => "• " + note).join("\n")
          : "";
    }

    function closePanel() {
      overlay.remove();
      if (activeUpdateRenderer === renderUpdate) activeUpdateRenderer = null;
    }

    function currentWebNotifications() {
      return notifyInput.checked;
    }

    function applyLanInfo(info) {
      lastLanInfo = info;
      if (!info) {
        lanInput.checked = false;
        lanInput.disabled = true;
        lanWarning.textContent = "";
        lanWarning.style.display = "none";
        lanShareBox.style.display = "none";
        currentLanUrl = "";
        lanUrlInput.value = "";
        lanQr.removeAttribute("src");
        return;
      }
      lanHint.textContent = t(info.external ? "lanHintExternal" : "lanHint");
      lanInput.checked = Boolean(info.enabled);
      lanInput.disabled = !info.supported;
      let warning = "";
      if (!info.supported) warning = t("lanOnlyShellFirst");
      else if (!info.external && !info.command_ready) warning = t("lanCommandMissing");
      else if (!info.available) warning = t("lanUnavailable");
      else if (info.external && info.enabled !== info.active) warning = t("lanRestartDsh");
      lanWarning.textContent = warning;
      lanWarning.style.display = warning ? "block" : "none";
      currentLanUrl = info.url || "";
      lanUrlInput.value = currentLanUrl;
      if (info.active && currentLanUrl) {
        lanShareBox.style.display = "block";
        if (info.qr_svg) {
          lanQr.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(info.qr_svg);
          lanQr.style.display = "block";
        } else {
          lanQr.removeAttribute("src");
          lanQr.style.display = "none";
        }
      } else {
        lanShareBox.style.display = "none";
        lanQr.removeAttribute("src");
      }
    }

    function refreshLan() {
      invoke("lite_get_lan_share")
        .then((info) => {
          applyLanInfo(info);
        })
        .catch((error) => {
          applyLanInfo(null);
          lanWarning.textContent = t("statusLanFailed") + error;
          lanWarning.style.display = "block";
        });
    }

    function applyLanWarningForLanguage() {
      if (lastLanInfo) applyLanInfo(lastLanInfo);
    }

    overlay.addEventListener("click", (event) => {
      if (event.target === overlay) closePanel();
    });
    closeBtn.addEventListener("click", closePanel);
    textarea.addEventListener("keydown", (event) => {
      if (event.key === "Escape") closePanel();
    });

    applyTexts(null);
    applyLanInfo(null);
    activeUpdateRenderer = renderUpdate;
    renderUpdate(latestUpdateInfo);
    languageSelect.value = "system";
    refreshLan();
    invoke("lite_get_update_state")
      .then(handleUpdateInfo)
      .catch(() => {});

    invoke("lite_get_settings")
      .then((info) => {
        lastInfo = info;
        textarea.value = info.command || "";
        proxyInput.value = info.proxy || "";
        notifyInput.checked = info.web_notifications !== false;
        languageSelect.value =
          info.language === "zh" || info.language === "en" ? info.language : "system";
        themeSelect.value = normalizeTheme(info.theme);
        applyThemeSetting(info.theme);
        applyEffectiveLanguage(info.effective_language);
        refreshChrome();
        applyTexts(info);
      })
      .catch((error) => {
        source.textContent = t("sourceError") + error;
      });

    languageSelect.addEventListener("change", () => {
      const language = languageSelect.value;
      status.textContent = t("statusLanguageChanging");
      invoke("lite_set_language", { language: language })
        .then(() => invoke("lite_get_settings"))
        .then((info) => {
          lastInfo = info;
          applyEffectiveLanguage(info.effective_language);
          refreshChrome();
          languageSelect.value =
            info.language === "zh" || info.language === "en" ? info.language : "system";
          themeSelect.value = normalizeTheme(info.theme);
          applyTexts(info);
          applyLanWarningForLanguage();
          renderUpdate(latestUpdateInfo);
          status.textContent = t("statusLanguageChanged");
        })
        .catch((error) => {
          status.textContent = t("statusLanguageFailed") + error;
        });
    });

    themeSelect.addEventListener("change", () => {
      const theme = normalizeTheme(themeSelect.value);
      const previous = currentThemeSetting;
      status.textContent = t("statusThemeChanging");
      applyThemeSetting(theme);
      invoke("lite_set_theme", { theme: theme })
        .then(() => {
          status.textContent = t("statusThemeChanged");
        })
        .catch((error) => {
          applyThemeSetting(previous);
          themeSelect.value = previous;
          status.textContent = t("statusThemeFailed") + error;
        });
    });

    notifyInput.addEventListener("change", () => {
      const enabled = currentWebNotifications();
      status.textContent = enabled ? t("statusNotifyEnabling") : t("statusNotifyDisabling");
      invoke("lite_set_web_notifications", { enabled: enabled })
        .then(() => {
          status.textContent = enabled ? t("statusNotifyOn") : t("statusNotifyOffState");
        })
        .catch((error) => {
          notifyInput.checked = !enabled;
          status.textContent = t("statusNotifyToggleFailed") + error;
      });
    });

    lanInput.addEventListener("change", () => {
      const enabled = lanInput.checked;
      status.textContent = t("statusLanRestarting");
      invoke("lite_set_lan_share", { enabled: enabled })
        .then((info) => {
          applyLanInfo(info);
          if (info.supported && info.restart_required) {
            if (info.external) {
              status.textContent = enabled
                ? t("statusLanExternalEnabled")
                : t("statusLanExternalDisabled");
              return undefined;
            }
            status.textContent = enabled ? t("statusLanEnabled") : t("statusLanDisabled");
            return invoke("lite_restart_harness").catch((error) => {
              status.textContent = t("statusLanRestartFailed") + error;
            });
          }
          status.textContent = t("statusLanSaved");
          return undefined;
        })
        .catch((error) => {
          lanInput.checked = !enabled;
          status.textContent = t("statusLanFailed") + error;
        });
    });

    lanCopyBtn.addEventListener("click", () => {
      if (!currentLanUrl) return;
      copyToClipboard(currentLanUrl)
        .then(() => {
          status.textContent = t("copied");
          lanCopyBtn.textContent = t("copied");
          setTimeout(() => {
            if (lanCopyBtn.isConnected) lanCopyBtn.textContent = t("copyLink");
          }, 1500);
        })
        .catch(() => {
          status.textContent = t("copyFailed");
          lanUrlInput.focus();
          lanUrlInput.select();
      });
    });

    checkUpdateBtn.addEventListener("click", () => {
      updateStatus.textContent = t("updateChecking");
      invoke("lite_check_update").catch((error) => {
        updateStatus.textContent = t("updateError") + error;
        invoke("lite_get_update_state").then(handleUpdateInfo).catch(() => {});
      });
    });

    downloadUpdateBtn.addEventListener("click", () => {
      updateStatus.textContent = t("updateDownloading");
      invoke("lite_download_update").catch((error) => {
        updateStatus.textContent = t("updateError") + error;
        invoke("lite_get_update_state").then(handleUpdateInfo).catch(() => {});
      });
    });

    installUpdateBtn.addEventListener("click", () => {
      updateStatus.textContent = t("updateInstalling");
      invoke("lite_install_update").catch((error) => {
        updateStatus.textContent = t("updateError") + error;
        invoke("lite_get_update_state").then(handleUpdateInfo).catch(() => {});
      });
    });

    testNotifyBtn.addEventListener("click", () => {
      if (!currentWebNotifications()) {
        status.textContent = t("statusNotifyOff");
        return;
      }
      invoke("lite_notify", { title: "DSH Lite", body: "Test notification from DSH Lite" })
        .then(() => {
          status.textContent = t("statusNotifySent");
        })
        .catch((error) => {
          status.textContent = t("statusNotifyFailed") + error;
        });
    });

    saveBtn.addEventListener("click", () => {
      status.textContent = t("statusSaving");
      invoke("lite_save_settings", {
        command: textarea.value,
        proxy: proxyInput.value,
        webNotifications: currentWebNotifications(),
        language: languageSelect.value,
        theme: themeSelect.value,
      })
        .then(() => {
          status.textContent = t("statusSaved");
        })
        .catch((error) => {
          status.textContent = t("statusSaveFailed") + error;
        });
    });

    restartBtn.addEventListener("click", () => {
      status.textContent = t("statusRestarting");
      invoke("lite_save_settings", {
        command: textarea.value,
        proxy: proxyInput.value,
        webNotifications: currentWebNotifications(),
        language: languageSelect.value,
        theme: themeSelect.value,
      })
        .then(() => invoke("lite_restart_harness"))
        .catch((error) => {
          status.textContent = t("statusRestartFailed") + error;
        });
    });

    quitBtn.addEventListener("click", () => {
      invoke("lite_quit").catch((error) => {
        status.textContent = t("statusQuitFailed") + error;
      });
    });

    textarea.focus();
  }

  function mount() {
    if (document.getElementById("__dsh_lite_overlay")) return;
    const rootEl = document.documentElement;
    if (!rootEl) return;
    const host = document.createElement("div");
    host.id = "__dsh_lite_overlay";
    host.style.cssText = "position:fixed;right:12px;bottom:12px;z-index:2147483647;";
    const root = host.attachShadow({ mode: "open" });
    overlayRoot = root;
    overlayHost = host;
    syncOverlayTheme();
    if (typeof overlayThemeMedia.addEventListener === "function") {
      overlayThemeMedia.addEventListener("change", syncOverlayTheme);
    } else if (typeof overlayThemeMedia.addListener === "function") {
      overlayThemeMedia.addListener(syncOverlayTheme);
    }
    const button = el(
      "button",
      "position:relative;display:flex;align-items:center;justify-content:center;width:34px;height:34px;padding:0;cursor:pointer;border:1px solid var(--dsh-lite-control-border);border-radius:999px;background:var(--dsh-lite-control-bg);color:var(--dsh-lite-button-fg);box-shadow:0 2px 8px var(--dsh-lite-control-shadow);",
    );
    button.innerHTML =
      '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="3"></circle><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"></path></svg>';
    const badge = el(
      "span",
      "position:absolute;top:-2px;right:-2px;width:9px;height:9px;border-radius:50%;background:var(--dsh-lite-accent);box-shadow:0 0 0 2px var(--dsh-lite-control-ring);display:none;",
    );
    button.appendChild(badge);
    updateBadge = badge;
    refreshChrome = function () {
      const tooltip = t("settingsTooltip");
      button.title = tooltip;
      button.setAttribute("aria-label", tooltip);
      if (updateBadge) updateBadge.title = t("updateBadge");
    };
    refreshChrome();
    button.addEventListener("click", () => openPanel(host, root));
    root.appendChild(button);
    rootEl.appendChild(host);
    installClipboardImagePaste();
    listenToEvent(DOWNLOAD_FINISHED_EVENT, (payload) => showDownloadToast(root, payload));
    listenToEvent(UPDATE_EVENT, handleUpdateInfo);
    listenToEvent(THEME_EVENT, applyThemeSetting);
    invoke("lite_get_update_state")
      .then(handleUpdateInfo)
      .catch(() => {});
    invoke("lite_get_settings")
      .then((info) => {
        applyThemeSetting(info.theme);
        if (applyEffectiveLanguage(info.effective_language)) {
          refreshChrome();
        }
        localizeSplash();
      })
      .catch(() => {});
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", mount, { once: true });
  } else {
    mount();
  }
})();
