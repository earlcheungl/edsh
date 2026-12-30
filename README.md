# edsh — DSH Lite 原生外壳

用一个轻量的 **Tauri v2（Rust）+ 系统 WebView** 外壳承载官方
[`@deepseek-ai/dsh`](https://www.npmjs.com/package/@deepseek-ai/dsh) Web 界面。
源码仓库名为 `edsh`，应用名、命令名和桌面入口为 **DSH Lite**。

外壳默认采用 **shell-first** 方式：先打开启动窗口，由外壳运行可自定义的启动命令，拿到
DSH 输出的带 token 地址后直接加载官方 Web UI；关闭外壳时同步回收整个 DSH 进程组。

```text
桌面图标 / dsh-lite
  └─ Tauri 外壳（启动页显示启动日志）
       └─ 登录 shell 执行启动命令
            └─ dsh web --port 0 --no-open
                 └─ 输出 dsh web: http://127.0.0.1:<port>/?token=...
                      └─ 外壳把该地址作为主窗口首次导航
```

## 功能

- shell-first 启动：外壳负责启动、监控并回收 DSH；启动失败时在窗口内显示错误和 stderr 尾部
- 启动失败恢复：识别第三方插件导致的 DSH 启动失败，自动或一键进入安全模式；保留已安装插件并备份 profile 与 DSH home 级 patch
- 插件兼容声明：`dsh-lite-shell` 声明支持的 DSH 版本范围，不兼容时由 DSH 自动跳过，可在 Plugins 页面更新或移除
- 启动日志实时刷新（最近 8 行，token 自动脱敏）
- 默认终端静默：启动日志只显示在启动页；设置 `DSH_LITE_VERBOSE=1` 可在终端输出完整诊断日志
- 自动完成 DSH 的 token 验证，不显示要求粘贴连接地址的页面
- 始终可见的图标式设置按钮：固定在窗口右下角，只显示齿轮图标，支持键盘焦点和 tooltip
- 设置面板：编辑启动命令、HTTP 代理、语言、主题与网页通知开关，保存、保存并重启、退出外壳、发送测试通知
- 页面通知桥：`window.dshShell.notify(title, body, { sessionId })`；点击通知会唤回窗口并切换到对应会话
- 局域网分享：在设置中开启后，把 DSH 绑定到当前局域网 IPv4，并在应用内显示二维码与可复制的分享链接；兼容插件/直启模式
- 应用更新：默认使用本仓库的发布源每 24 小时自动检查，也可配置其他清单地址，手动检查、下载、校验并替换程序后重启
- 剪贴板图片粘贴：在本机回环页面中按 Ctrl+V 可把剪贴板图片粘贴到输入框
- 界面中英双语与外壳主题：语言默认跟随系统，可在设置中即时切换；外壳界面可跟随系统或固定浅色/深色
- 原生托盘（显示/隐藏、退出）；默认关闭到托盘，无托盘时关闭即退出
- 单实例、窗口尺寸/位置/最大化持久化
- Linux 停靠栏集成：窗口应用 ID 与 `.desktop` 文件名一致，Wayland/X11 下显示正确图标并按应用分组
- 外链交给系统浏览器；`about:blank` 登录弹窗保留为关联 Tauri 窗口
- 下载保存到系统下载目录，遇到同名文件自动去重；完成后在窗口顶部提示并可“在文件夹中显示”
- 兼容旧插件模式：在 DSH web profile 中安装插件时，`dsh web` 可拉起原生客户端

## 快速开始

从源码构建需要 Rust ≥ 1.85、Node.js ≥ 24.9，以及 Linux 上的 GTK3 / WebKitGTK 4.1 开发包。
托盘依赖 `libayatana-appindicator` 或发行版等效包。常见 Debian/Ubuntu 包名为
`libwebkit2gtk-4.1-dev`、`libgtk-3-dev`、`libayatana-appindicator3-dev`；
Fedora 对应 `webkit2gtk4.1-devel`、`gtk3-devel`、`libayatana-appindicator-gtk3-devel`。

```bash
cd src-tauri
cargo build --release
cd ..
./scripts/install.sh
```

`install.sh` 默认写入 `~/.dsh` 并生成桌面集成文件：

- `~/.dsh/bin/dsh-lite-shell`：原生客户端
- `~/.dsh/profiles/web`：可选的 `dsh-lite-shell` 插件（通知和旧直接启动模式）
- `~/.local/bin/dsh-lite`：命令行启动器
- `~/.local/share/applications/dev.ecl.dsh-lite.desktop` 与图标

可用 `--bin <path>` 指定客户端，用 `--dsh-home <dir>` 指定 DSH home。安装器会备份被修改的
profile `package.json`，不会改动 DSH 保留的 `desktop` profile。

Linux 窗口使用与桌面入口一致的应用 ID（`dev.ecl.dsh-lite`），桌面入口带有
`StartupWMClass=dev.ecl.dsh-lite`，因此停靠栏可以把窗口关联到 DSH Lite 并显示正确图标。
从旧版本升级时如果 DSH Lite 仍在运行，请先完全退出应用再重新启动，否则新启动会只唤醒旧实例。
如果 GNOME 仍显示旧图标，注销并重新登录一次即可刷新 Shell 的图标缓存。

首次通过默认命令启动时，npm/pnpm 需要解析并下载 DSH 及依赖树，可能耗时数分钟。启动页会
显示 npm 的 HTTP 进度；之后会使用本地缓存。若机器上已有 DSH CLI，可在设置中直接指定
`dsh web --port 0 --no-open`，省去首次下载。

## 设置

设置按钮注入 `main` 与 `splash` 两个窗口，使用 Shadow DOM 隔离 DSH 页面样式，挂在
`document.documentElement` 上，因此页面替换 `body` 后仍然存在。按钮固定在右下角，仅显示
齿轮 SVG 图标；悬停提示和 `aria-label` 为 “DSH Lite shell settings”。

面板支持：

- **启动命令**：留空恢复默认；通过登录 shell 执行
- **HTTP 代理**：可选，例如 `http://127.0.0.1:7890`
- **语言**：跟随系统 / 中文 / English，切换后界面与托盘菜单立即生效
- **主题**：跟随系统 / 浅色 / 深色，立即作用于外壳界面（启动页、设置面板、下载提示和错误页）
- **网页通知**：控制页面通过 `window.dshShell.notify()` 发出的系统通知；面板同时显示系统权限状态，被拒绝时提示去系统设置开启
- **局域网分享**：绑定当前局域网 IPv4，显示二维码、分享链接和“复制链接”；shell-first 下切换会重启 DSH 并中断正在运行的任务，插件/直启模式下需重启 `dsh web` 后生效
- **保存** / **保存并重启**：重启会在进程内停止旧 DSH、销毁窗口、重建启动页并重新启动 DSH
- **退出 DSH Lite**：同步停止 DSH 进程组后退出
- **发送测试通知**

## 页面通知 API

```js
// 发送系统通知；第三个参数可选，用于把会话信息带回页面
await window.dshShell.notify("Agent finished", "Session complete", { sessionId: "..." });

// 点击通知后回调；返回取消订阅函数
const off = window.dshShell.onNotificationClick(({ sessionId, title, body }) => {
  // 切换到对应会话
});

// 也可以监听 DOM 事件
window.addEventListener("dshshell:notification-click", (event) => {
  console.log(event.detail);
});
```

点击通知时，外壳会恢复主窗口，再把通知里携带的 `sessionId` 交给页面；外壳自身会在当前页面中点击侧栏里对应会话的行。
如果该会话没有显示在侧栏列表（例如已归档），外壳只恢复窗口，页面仍可通过 `onNotificationClick` 自行处理。
通知点击依赖桌面通知服务支持标准 freedesktop 动作；部分桌面环境可能不回报点击。
标准 `new Notification()` 由 Tauri 通知插件直接处理，不受“网页通知”开关控制；需要统一开关时请使用
`window.dshShell.notify()`。

## 局域网分享

在设置面板打开“局域网分享”后，外壳会用当前主局域网 IPv4 启动 DSH，主窗口和分享链接都使用该地址。
面板会显示二维码和包含访问令牌的分享链接，可以直接复制；同一 Wi-Fi / 局域网内的手机或电脑扫码或打开链接即可访问。
shell-first 下切换开关会自动重启 DSH，正在运行的任务会中断；重启后端口和令牌会更新，旧链接失效。

shell-first 模式要求所用 DSH CLI 支持 `--host` 与 `--trusted-host`（DSH 0.4.x）。
外壳通过环境变量 `DSH_LITE_WEB_ARGS` 传递局域网参数：默认命令已经引用它，简单的单行自定义命令会被自动追加参数；
其他自定义命令请在命令中保留未加引号的 `$DSH_LITE_WEB_ARGS`，否则局域网分享无法生效。

插件/直启模式下，外壳把选择写入配置；已安装的 `dsh-lite-shell` 插件在 DSH 下次启动时读取该配置，
直接把 DSH 绑定到局域网 IPv4。开启或关闭分享后需要重启 `dsh web`，主窗口和端口会随重启更新。
如果直启的 DSH 本身已绑定局域网地址，外壳也会识别并显示该地址的分享链接。
分享链接等同于可访问该 DSH 的凭据，请只在信任的人和网络中分享。

## 应用更新

应用内置了更新流程，默认使用本仓库的发布源：
`https://github.com/earlcheungl/edsh/releases/latest/download/latest.json`。
可以用下面的方式覆盖默认源，或在设置中点击“检查更新”前先确认更新源：

- 环境变量 `DSH_LITE_UPDATE_URL`
- 或配置文件中的 `updateUrl`

配置文件省略 `updateUrl` 时使用默认源；把 `updateUrl` 显式设为空字符串可关闭自动检查和手动检查。

更新清单使用与 DshShell 相同的 `latest.json` 形状，例如：

```json
{
  "product": "DSH Lite",
  "version": "0.2.0",
  "build": 2,
  "url": "https://example.com/downloads/dsh-lite-shell",
  "sha256": "<64 位十六进制 SHA-256>",
  "notes": ["中文更新说明"],
  "notes_en": ["English release notes"]
}
```

`build` 大于当前构建号（`APP_BUILD`）时视为更新；没有 `build` 时按 `version` 比较。`url` 必须指向一个可直接运行的
独立可执行文件或 AppImage（Unix）。清单地址必须使用 HTTPS；本机回环地址允许 HTTP 便于测试。
下载后会强制校验 `sha256`，替换程序并自动重启；在 Unix 上替换正在运行的可执行文件是安全的。
AppImage 会替换启动时 `APPIMAGE` 环境变量指向的文件，而不是临时挂载目录中的可执行文件。

配置了更新源后，应用启动约 5 秒后会检查一次，并在 24 小时内不重复自动检查；也可以在设置面板中手动检查。
发现有可用更新时，右下角齿轮按钮会出现提示点，设置面板的“应用更新”区域会显示版本、更新说明和下载/安装按钮。
更新请求优先使用配置中的 `proxy`，未配置时使用 `HTTP_PROXY` / `HTTPS_PROXY` / `ALL_PROXY` 环境变量，
Linux 上如果都没有则读取 GNOME 系统代理。清单和下载失败会自动重试 3 次，下载还会校验字节数和 SHA-256。
替换前请确认当前程序或 AppImage 所在目录可写；安装会中断正在运行的 DSH 任务。
本仓库通过 GitHub Releases 发布：推送 `v*` 标签后，`.github/workflows/release.yml` 会构建 Linux 客户端，
生成并上传 `latest.json` 与 `dsh-lite-shell`，默认更新源指向该发布清单。

Linux 上程序启动时会同步已安装的桌面图标与当前内嵌图标，并在需要时刷新 `hicolor` 图标缓存；安装脚本也会安装
32/128/512 三种尺寸的图标并刷新缓存。

启动命令优先级（高到低）：

1. 环境变量 `DSH_LITE_COMMAND`
2. `$XDG_CONFIG_HOME/dsh-lite/config.json`（默认 `~/.config/dsh-lite/config.json`）的 `command`
3. 默认命令

默认命令：

```sh
if [ -n "${DSH_LITE_NODE_BIN:-}" ] && [ -d "$DSH_LITE_NODE_BIN" ]; then export PATH="$DSH_LITE_NODE_BIN:$PATH"; fi
export npm_config_loglevel=http
export npm_config_prefer_offline=true
export npm_config_audit=false
export npm_config_fund=false
if command -v pnpm >/dev/null 2>&1; then exec pnpm dlx @deepseek-ai/dsh@next web --port 0 --no-open $DSH_LITE_WEB_ARGS; else exec npx -y @deepseek-ai/dsh@next web --port 0 --no-open $DSH_LITE_WEB_ARGS; fi
```

自定义命令必须向标准输出打印形如 `dsh web: http://127.0.0.1:<port>/?token=...` 的就绪行，
建议使用 `--port 0 --no-open`。启动前外壳会寻找 Node ≥ 24.9（环境变量 `DSH_LITE_NODE_BIN`、
nvm、fnm、mise、asdf、Volta、常见 bin 目录及 `PATH`），并把找到的目录通过
`DSH_LITE_NODE_BIN` 注入启动环境。使用局域网分享时，外壳还会把 `DSH_LITE_WEB_ARGS` 设为
`--host <局域网 IPv4> --trusted-host <局域网 IPv4>`（未开启时为空）。
旧版本保存的默认命令会自动按当前默认命令处理，无需手动修改。

配置示例：

```json
{
  "command": "npx -y @deepseek-ai/dsh@next web --port 0 --no-open",
  "proxy": "http://127.0.0.1:7890",
  "webNotifications": true,
  "language": "zh",
  "theme": "system",
  "lanShare": false
}
```

`language` 可省略（跟随系统）或设为 `zh` / `en`；`theme` 可省略（跟随系统）或设为 `light` / `dark`；
`webNotifications` 省略时默认开启；`lanShare` 省略或为 `false` 时关闭；
`updateUrl` 省略时使用默认发布源，设为空字符串时关闭更新检查；`lanIp` 由外壳在开启局域网分享时写入，
供插件/直启模式在 DSH 启动时读取。

代理会以 `http_proxy`、`https_proxy`、`HTTP_PROXY`、`HTTPS_PROXY`、
`NODE_USE_ENV_PROXY=1` 注入 DSH 进程；`NO_PROXY` / `no_proxy` 排除回环地址。

配置文件与页面共享一个受控的 Tauri IPC 面：仅 `main`、`splash` 窗口以及
`http://127.0.0.1:*`、`http://localhost:*` 页面可调用设置、重启、退出、通知、下载提示以及
安全模式恢复相关的 `lite_*` 命令，以及通知插件自身的权限/通知命令；其中安全模式恢复与
剪贴板图片读取只允许本机窗口。开启局域网分享时，外壳会在运行时为当前
`http://<局域网 IPv4>:*` 的 `main` 窗口追加同等权限，但不包括安全模式恢复和剪贴板图片读取；
不暴露任意 shell 接口。

## 启动、退出与兼容模式

shell-first 的进程回收覆盖以下路径：

- 关闭主窗口（无托盘时）
- 关闭启动窗口且主窗口尚未创建
- 托盘 Quit
- 设置面板“退出 DSH Lite”
- 应用退出事件

回收时向 DSH 进程组发送 SIGTERM，等待最多 5 秒，再发送 SIGKILL 并 `wait`。子进程设置
`PR_SET_PDEATHSIG(SIGTERM)` 兜底。启动失败（例如命令永不打印就绪行）时，关闭启动窗口同样
会停止该进程组。

兼容模式：

| 模式 | 入口 | 行为 |
| --- | --- | --- |
| Shell-first（默认） | `dsh-lite` / 桌面图标 | 外壳启动并托管 DSH，读取 `dsh web:` 地址，退出时回收进程组 |
| Plugin/direct | 已安装插件的 `dsh web` | 插件读取带 token 的地址，以 `DSH_LITE_URL` 启动客户端 |

shell-first 下外壳设置 `DSH_LITE_MANAGED_BY_SHELL=1`；已安装的插件不会重复拉起客户端，只监听
agent 完成、错误和提问事件，把 `dsh-lite-notify: {...}` 写到 stdout 交给外壳显示系统通知。
使用未安装插件的 profile 时，仅缺少这些通知，不影响启动和界面。
插件/直启模式下，插件还会在 DSH 启动时读取外壳的 `lanShare` 配置，把 web server 绑定到
局域网 IPv4；修改局域网分享设置后需要重启 `dsh web` 才会生效。

## 启动失败与安全模式

DSH 在加载 profile 时会先检查插件包声明的 DSH 版本要求（`engines.dsh` 或 DSH 的
peerDependencies）。不兼容的 bundle 会被跳过，通常不会让整个启动失败；`dsh-lite-shell`
插件声明支持 DSH 0.4.x，在支持范围之外的 DSH 上会被自动跳过。此时 shell-first 仍可使用，
只是 agent 事件通知会暂时缺失；旧插件直启模式需要更新或移除插件后才能使用。

如果 DSH 仍因插件或 profile 配置而无法启动：

- 当 DSH 的启动错误列出第三方插件、启动命令使用 `web` profile，且 web profile 或 DSH home
  存在额外的 bundle 或 patch 配置时，DSH Lite 会自动进入一次安全模式并重启。
- 其他 shell-first 失败（包括运行中意外退出）会在错误页显示“禁用额外插件、备份并移除
  profile/home patch 并重启”按钮；该按钮会重置 `web` profile 与 home patch，并且只在由
  `main` / `splash` 本机窗口打开错误页时显示。

安全模式会：

- 把 `$DSH_HOME/profiles/web` 的 `dsh.profile.bundles` 恢复为 DSH 默认的
  `@deepseek-ai/dsh-base`、`@deepseek-ai/dsh-web-app`；
- 把该 profile 的 `cordis.patch.yml` 备份为同目录的 `cordis.patch.yml.bak-<时间戳>`，然后移除当前 patch；
- 把 `$DSH_HOME/cordis.patch.yml` 备份为 `cordis.patch.yml.bak-<时间戳>`，然后移除当前 patch；
- 保留已安装的插件包、`node_modules`、依赖声明和其他 profile 文件，不删除插件；
- 不处理 `web` 以外的其他 profile。

重启后，在 DSH 的 **Plugins** 页面可以看到仍已安装但未启用的插件，更新、移除或重新启用
它们即可。如果启动命令自行覆盖了 `DSH_HOME`，外壳无法判断要恢复哪个 profile，因此不会提供
安全模式恢复。

## 测试

测试使用隔离的 `DSH_HOME` 和 XDG 目录，不触碰真实 `~/.dsh`。先准备可用的 `dsh` CLI：

```bash
# shell-first 端到端
DSH_LITE_COMMAND='dsh web --port 0 --no-open' ./scripts/run-shell-test.sh

# 插件直启兼容模式
./scripts/run-test.sh

# Rust 单元测试（命令识别、profile 恢复、权限过滤等）
(cd src-tauri && cargo test)
```

可选环境变量：`DSH_LITE_NO_TRAY=1`、`DSH_LITE_SELFTEST_CLOSE_MS=<ms>`（等待主窗口后关闭）、
`DSH_LITE_SELFTEST_CLOSE_SPLASH_MS=<ms>`（关闭启动窗口）、`DSH_LITE_TEST_NOTIFY_MS=<ms>`、
`DSH_LITE_SHELL=<bin>`、`DSH_HOME=<dir>`、`DSH_LITE_COMMAND=<cmd>`、
`DSH_LITE_VERBOSE=1`（把外壳与 harness 的调试日志输出到终端）。

## 已知限制

- 未提供 AppImage/Flatpak/发行版包构建和代码签名；剪贴板图片粘贴只在 Linux 本机回环页面可用，
  通过局域网地址打开的页面不读取主机剪贴板
- 点击通知会唤回窗口并尝试跳到侧栏中可见的对应会话；跳转依赖 DSH 侧栏的会话行标记，
  已归档或尚未显示的会话只唤回窗口
- shell-first 局域网分享需要支持 `--host` / `--trusted-host` 的 DSH CLI；插件/直启模式依赖
  在 DSH 启动时加载的 `dsh-lite-shell` 插件，修改设置后需重启 `dsh web`
- 安全模式恢复不处理 `web` 以外的 profile，也不会自动升级或删除已安装插件
- 自更新只支持替换独立可执行文件与 AppImage（Unix）；deb/rpm/Flatpak 原地更新需要另行实现，
  发布清单需使用 HTTPS 和 SHA-256
- 未实现双应用分屏、应用图标切换，以及 macOS 专属的透明度/置顶/菜单栏功能
- 主题切换只作用于外壳界面（启动页、设置面板、下载提示和错误页），不改变 DSH 页面自身主题
- 安装脚本只提供 Linux 桌面集成；其他平台的 Tauri 构建需另行打包

## 许可与致谢

本项目使用 MIT License，见 `LICENSE`。早期架构参考
[`s3yf1337/dsh-desktop`](https://github.com/s3yf1337/dsh-desktop)（MIT）；当前应用图标为 DSH Lite 原创绘制。
其许可文本与声明见 `THIRD_PARTY_NOTICES.md`。DSH Lite 是社区外壳，与 DeepSeek 无隶属关系。
