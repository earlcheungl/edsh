import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

/**
 * Minimal dsh-lite-shell plugin for DSH 0.4.x.
 *
 * Mounts on the web surface, waits for the loader to settle (the server is
 * bound by then), spawns the Tauri render client with the authenticated
 * loopback URL in DSH_LITE_URL, and pipes agent lifecycle events into the
 * client's stdin as JSON control lines for native notifications.
 */

export const name = "dsh-lite-shell";

export const inject = ["webServer"];

function resolveDshHome() {
  const value = process.env.DSH_HOME;
  if (typeof value === "string" && value.trim() !== "") return value;
  return join(homedir(), ".dsh");
}

function findOnPath(bin) {
  const pathEnv = process.env.PATH ?? "";
  for (const dir of pathEnv.split(process.platform === "win32" ? ";" : ":")) {
    if (dir === "") continue;
    for (const candidate of [join(dir, bin), join(dir, bin + ".exe")]) {
      if (existsSync(candidate)) return candidate;
    }
  }
  return undefined;
}

function resolveShellBinary() {
  const explicit = process.env.DSH_LITE_SHELL;
  if (typeof explicit === "string" && explicit.trim() !== "") {
    if (explicit.includes("/") || explicit.includes("\\")) {
      if (!existsSync(explicit)) throw new Error(`configured shell binary not found: ${explicit}`);
      return explicit;
    }
    return explicit;
  }
  const homeBin = join(resolveDshHome(), "bin", process.platform === "win32" ? "dsh-lite-shell.exe" : "dsh-lite-shell");
  if (existsSync(homeBin)) return homeBin;
  const onPath = findOnPath("dsh-lite-shell");
  if (onPath !== undefined) return onPath;
  const local = join(homedir(), ".local", "bin", "dsh-lite-shell");
  if (existsSync(local)) return local;
  return undefined;
}

export function apply(ctx) {
  let child;
  let disposed = false;
  const managedByShell = process.env.DSH_LITE_MANAGED_BY_SHELL === "1";
  const titles = new Map();
  const running = new Map();
  const disposeListeners = [];

  const stopChild = () => {
    if (child !== undefined && child.exitCode === null && !child.killed) {
      try {
        child.kill("SIGTERM");
      } catch {
        // best-effort cleanup
      }
    }
  };

  const writeControl = (message) => {
    if (managedByShell) {
      // Shell-first mode: the shell is the parent process and reads this
      // harness's stdout; emit a protocol line it can forward to the native
      // notification bridge.
      try {
        process.stdout.write("dsh-lite-notify: " + JSON.stringify(message) + "\n");
      } catch {
        // best-effort
      }
      return;
    }
    if (child === undefined || child.stdin === null || child.stdin.destroyed) return;
    try {
      child.stdin.write(JSON.stringify(message) + "\n");
    } catch {
      // pipe closed; the exit handler owns teardown
    }
  };

  const agentTitle = (id) => {
    const title = titles.get(id);
    return typeof title === "string" && title !== "" ? title : `session ${id}`;
  };

  const errorText = (error, sessionId) => {
    const detail = error instanceof Error ? error.message : String(error ?? "unknown error");
    const trimmed = detail.length > 160 ? detail.slice(0, 157) + "…" : detail;
    return `Session ${sessionId ?? "?"}: ${trimmed}`;
  };

  const questionText = (args) => {
    let parsed = args;
    if (typeof parsed === "string") {
      try {
        parsed = JSON.parse(parsed);
      } catch {
        return "The agent is asking you a question.";
      }
    }
    const first = Array.isArray(parsed?.questions) ? parsed.questions[0] : undefined;
    if (first !== undefined && typeof first.question === "string") {
      const header = typeof first.header === "string" && first.header !== "" ? `${first.header}: ` : "";
      return header + first.question;
    }
    return "The agent is asking you a question.";
  };

  if (typeof ctx.on === "function") {
    disposeListeners.push(ctx.on("agent/status", ({ agent, status }) => {
      const id = agent?.id;
      if (id === undefined) return;
      const wasRunning = running.get(id) ?? false;
      const isRunning = status === "running";
      running.set(id, isRunning);
      if (wasRunning && !isRunning) {
        const title = agentTitle(id);
        writeControl({
          event: "notify",
          title: "Agent finished",
          body: title !== `session ${id}`
            ? `"${title}" — work complete.`
            : `Session ${id} finished its work.`,
          sessionId: id,
        });
      }
    }));
    disposeListeners.push(ctx.on("agent/error", ({ agent, error }) => {
      writeControl({
        event: "notify",
        title: "Agent error",
        body: errorText(error, agent?.id),
        sessionId: agent?.id,
      });
    }));
    disposeListeners.push(ctx.on("session/event", (session, event) => {
      if (event?.type === "session/title" && typeof event.data?.title === "string") {
        titles.set(session?.id, event.data.title);
      } else if (event?.type === "tool/call" && event.data?.name === "ask_user_question") {
        writeControl({
          event: "notify",
          title: "Question",
          body: questionText(event.data.arguments),
          sessionId: session?.id,
        });
      }
    }));
  }

  ctx.effect(() => () => {
    disposed = true;
    for (const dispose of disposeListeners) {
      try {
        dispose();
      } catch {
        // disposal is best-effort
      }
    }
    stopChild();
  });

  const open = () => {
    if (disposed) return;
    // In shell-first mode the native shell already owns the window and launched
    // this harness itself; do not spawn a second client.
    if (managedByShell) return;
    const server = ctx.get("webServer");
    if (server === undefined) return;

    // DSH 0.4: entry URLs (including the process launch token) are collected
    // synchronously through the `webserver/entry-url` event by entry-URL
    // providers. connection.authenticatedUrl no longer exists in 0.4.
    const webApp = ctx.get("webApp");
    let base = `http://127.0.0.1:${server.port}/`;
    try {
      if (typeof webApp?.getAdvertisedUrl === "function") base = webApp.getAdvertisedUrl();
    } catch (error) {
      console.error(`dsh lite: could not read advertised URL: ${error instanceof Error ? error.message : String(error)}`);
    }

    let url = base;
    try {
      const entries = [];
      ctx.emit(server, "webserver/entry-url", base, entries);
      const tokenEntry = entries.find((entry) => {
        try {
          return Boolean(new URL(entry.url).searchParams.get("token"));
        } catch {
          return false;
        }
      });
      const entry = tokenEntry ?? entries.find((candidate) => candidate.open) ?? entries[0];
      if (entry?.url) url = entry.url;
    } catch (error) {
      console.error(`dsh lite: could not collect entry URL: ${error instanceof Error ? error.message : String(error)}`);
    }

    let bin;
    try {
      bin = resolveShellBinary();
    } catch (error) {
      console.error(`dsh lite: ${error instanceof Error ? error.message : String(error)}`);
      return;
    }
    if (bin === undefined) {
      console.error("dsh lite: native shell binary not found; set DSH_LITE_SHELL or install it in $DSH_HOME/bin or PATH");
      return;
    }

    child = spawn(bin, [], {
      env: { ...process.env, DSH_LITE_URL: url, DSH_LITE_MANAGED_BY_PLUGIN: "1" },
      stdio: ["pipe", "inherit", "inherit"],
    });

    if (child.stdin !== null) {
      child.stdin.on("error", () => {
        // The client may close stdin on quit; nothing to do.
      });
    }

    child.on("error", (error) => {
      console.error(`dsh lite: failed to start ${bin}: ${error.message}`);
      child = undefined;
    });

    child.on("exit", (code, signal) => {
      if (disposed) return;
      if (signal !== null) return;
      child = undefined;
      if (code === 0) {
        console.log("dsh lite: window closed; shutting the harness down");
        if (process.platform === "win32") {
          process.exit(0);
        } else {
          process.kill(process.pid, "SIGTERM");
        }
      } else {
        console.error(`dsh lite: native shell exited with code ${code}`);
      }
    });

    // Optional smoke-test hook: ask the client to show a test notification.
    if (process.env.DSH_LITE_TEST_NOTIFY_MS) {
      const delay = Number(process.env.DSH_LITE_TEST_NOTIFY_MS);
      if (Number.isFinite(delay) && delay >= 0) {
        setTimeout(() => {
          writeControl({
            event: "notify",
            title: "DSH Lite",
            body: "Test notification from dsh-lite-shell",
          });
        }, delay);
      }
    }
  };

  const loader = ctx.get("loader");
  const settled = typeof loader?.await === "function" ? loader.await() : undefined;
  if (settled === undefined) {
    open();
  } else {
    settled.then(open, () => {});
  }
}
