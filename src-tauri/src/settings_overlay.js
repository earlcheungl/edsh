(function () {
  if (window.__dshLiteOverlayInstalled) return;
  window.__dshLiteOverlayInstalled = true;

  function invoke(command, args) {
    const api = window.__TAURI__ && window.__TAURI__.core;
    if (api && typeof api.invoke === "function") return api.invoke(command, args);
    const internals = window.__TAURI_INTERNALS__;
    if (internals && typeof internals.invoke === "function") return internals.invoke(command, args);
    return Promise.reject(new Error("Tauri IPC is unavailable"));
  }

  try {
    window.dshShell = Object.assign(window.dshShell || {}, {
      notify: function (title, body) {
        return invoke("lite_notify", {
          title: title == null ? "DeepSeek Harness" : String(title),
          body: body == null ? "" : String(body),
        });
      },
    });
  } catch (_error) {
    // best-effort page notification bridge
  }

  function el(tag, style, text) {
    const node = document.createElement(tag);
    if (style) node.style.cssText = style;
    if (text !== undefined) node.textContent = text;
    return node;
  }

  function openPanel(host, root) {
    if (root.querySelector(".dsh-lite-panel")) return;

    const overlay = el(
      "div",
      "position:fixed;inset:0;z-index:2147483647;background:rgba(0,0,0,.55);display:flex;align-items:center;justify-content:center;",
    );
    const panel = el(
      "div",
      "width:min(760px,92vw);max-height:86vh;overflow:auto;box-sizing:border-box;padding:18px;border:1px solid #3a3a42;border-radius:12px;background:#1b1b1f;color:#e8e8ea;box-shadow:0 10px 40px rgba(0,0,0,.5);font:14px system-ui,sans-serif;",
    );
    panel.className = "dsh-lite-panel";
    overlay.appendChild(panel);

    const title = el("h2", "margin:0 0 10px;font-size:17px;", "DSH Lite 外壳设置");
    const source = el("div", "margin:0 0 8px;font-size:12px;color:#a9a9b3;", "正在读取…");
    const label = el("label", "display:block;margin:8px 0 4px;font-size:13px;color:#c9c9d1;", "启动命令（留空 = 使用默认命令）");
    const textarea = el(
      "textarea",
      "width:100%;box-sizing:border-box;min-height:120px;padding:10px;border:1px solid #3a3a42;border-radius:8px;background:#111114;color:#eee;font:12px ui-monospace,monospace;resize:vertical;",
    );
    textarea.spellcheck = false;
    const proxyLabel = el("label", "display:block;margin:10px 0 4px;font-size:13px;color:#c9c9d1;", "HTTP 代理（可选，例如 http://127.0.0.1:7890；留空 = 关闭）");
    const proxyInput = el(
      "input",
      "width:100%;box-sizing:border-box;padding:8px 10px;border:1px solid #3a3a42;border-radius:8px;background:#111114;color:#eee;font:13px ui-monospace,monospace;",
    );
    proxyInput.type = "text";
    proxyInput.placeholder = "http://127.0.0.1:7890";
    const hint = el(
      "div",
      "margin:6px 0 10px;font-size:12px;color:#a9a9b3;white-space:pre-wrap;",
      "命令通过登录 shell 运行；必须输出形如 dsh web: http://127.0.0.1:PORT/?token=... 的就绪行。",
    );
    const buttons = el("div", "display:flex;gap:8px;flex-wrap:wrap;justify-content:flex-end;");
    const testNotifyBtn = el("button", "cursor:pointer;border:1px solid #3a3a42;border-radius:8px;padding:8px 14px;background:#26262c;color:#eee;", "发送测试通知");
    const closeBtn = el("button", "cursor:pointer;border:1px solid #3a3a42;border-radius:8px;padding:8px 14px;background:#26262c;color:#eee;", "关闭");
    const saveBtn = el("button", "cursor:pointer;border:1px solid #3a3a42;border-radius:8px;padding:8px 14px;background:#26262c;color:#eee;", "保存");
    const restartBtn = el("button", "cursor:pointer;border:1px solid #4d5bd8;border-radius:8px;padding:8px 14px;background:#3a46b8;color:#fff;", "保存并重启外壳");
    const quitBtn = el("button", "cursor:pointer;border:1px solid #7a3a3a;border-radius:8px;padding:8px 14px;background:#5a2a2a;color:#fff;", "退出 DSH Lite");
    const status = el("div", "margin-top:8px;min-height:16px;font-size:12px;color:#a9a9b3;", "");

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
    panel.appendChild(hint);
    panel.appendChild(buttons);
    panel.appendChild(status);
    root.appendChild(overlay);

    overlay.addEventListener("click", (event) => {
      if (event.target === overlay) overlay.remove();
    });
    closeBtn.addEventListener("click", () => overlay.remove());
    textarea.addEventListener("keydown", (event) => {
      if (event.key === "Escape") overlay.remove();
    });

    invoke("lite_get_settings")
      .then((info) => {
        textarea.value = info.command || "";
        proxyInput.value = info.proxy || "";
        source.textContent =
          "当前来源：" + info.source + " ｜ 配置文件：" + info.config_path +
          (info.env_override ? " ｜ 注意：环境变量 DSH_LITE_COMMAND 优先级更高，保存后需取消该变量才不会覆盖" : "");
        hint.textContent =
          "默认命令：\n" + info.default_command +
          "\n\n命令通过登录 shell 运行；必须输出形如 dsh web: http://127.0.0.1:PORT/?token=... 的就绪行。" +
          "\n留空保存 = 恢复默认。";
      })
      .catch((error) => {
        source.textContent = "无法读取设置：" + error;
      });

    testNotifyBtn.addEventListener("click", () => {
      invoke("lite_notify", { title: "DSH Lite", body: "Test notification from DSH Lite" })
        .then(() => { status.textContent = "测试通知已发送"; })
        .catch((error) => { status.textContent = "通知失败：" + error; });
    });

    saveBtn.addEventListener("click", () => {
      status.textContent = "保存中…";
      invoke("lite_save_settings", { command: textarea.value, proxy: proxyInput.value })
        .then(() => {
          status.textContent = "已保存；重启外壳后生效（或点“保存并重启外壳”）。";
        })
        .catch((error) => {
          status.textContent = "保存失败：" + error;
        });
    });

    restartBtn.addEventListener("click", () => {
      status.textContent = "保存并重启中（会停止当前 DSH 进程）…";
      invoke("lite_save_settings", { command: textarea.value, proxy: proxyInput.value })
        .then(() => invoke("lite_restart_harness"))
        .catch((error) => {
          status.textContent = "重启失败：" + error;
        });
    });

    quitBtn.addEventListener("click", () => {
      invoke("lite_quit").catch((error) => {
        status.textContent = "退出失败：" + error;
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
    const button = el(
      "button",
      "display:flex;align-items:center;justify-content:center;width:34px;height:34px;padding:0;cursor:pointer;border:1px solid rgba(255,255,255,.25);border-radius:999px;background:rgba(20,20,24,.82);color:#eee;box-shadow:0 2px 8px rgba(0,0,0,.35);",
    );
    button.innerHTML =
      '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="3"></circle><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"></path></svg>';
    button.title = "DSH Lite shell settings";
    button.setAttribute("aria-label", "DSH Lite shell settings");
    button.addEventListener("click", () => openPanel(host, root));
    root.appendChild(button);
    rootEl.appendChild(host);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", mount, { once: true });
  } else {
    mount();
  }
})();
