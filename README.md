# Smartsole 4.0

面向 Windows 11 x64 的智能鞋垫工作台。应用使用 Rust、Tauri 2、Vue 3 与严格 TypeScript。当前可离线打开五个工作区，查看连接、采集和保存状态，并保存外观偏好。无设备时只展示空状态。未开放的采集、分析和历史功能不提供示例读数。Three.js 用于后续足部姿态和动捕骨架。

[技术设计](技术文档.md) · [任务和进度](https://github.com/Weber-5/SmartInsole/milestones) · [工作约定](AGENTS.md) · [验收地图](.cursor/skills/verify-smartsole/features/README.md)

## 串口接收器

1. 打开「设备管理」，插入接收器后点「刷新端口」，通过设备管理器和实物标识核对端口。蓝牙虚拟串口与 USB 接收器会分开标注。切勿按端口号或连接顺序判断足侧。
2. 默认 512000 bit/s、8 数据位、无校验、1 停止位、无流控。可更改并恢复预设。点「连接串口」后核对驱动实际接受的值。若占用，先关闭其他串口工具。若配置失败，核对驱动和设备资料。
3. 原始预览显示来源、连接代次、主机时间、字节数及最近的读取块。识别说明书中两类连接提示，其他输入保留为片段或待核验数据。5 秒无负载时提示检查，不据此推断丢包。文本和十六进制均只作诊断。
4. 「关闭预览」清空显示缓存，继续接收和计数。要释放端口或更换接收器，请点「断开串口」。重连产生新代次。连接、预览和关闭都不生成试次。

## Windows 构建

开发机准备 [Tauri 2 的 Windows 依赖](https://v2.tauri.app/start/prerequisites/#windows)，包括 MSVC 桌面 C++ 构建工具、Windows SDK、WebView2 和稳定版 Rust（x86_64-pc-windows-msvc）。另需 Node.js 22.12+、npm、Git 与 GitHub CLI。用 PowerShell 从仓库根目录执行，首次下载依赖需要网络或本地缓存。

```powershell
npm.cmd ci
npm.cmd --prefix verification ci
npm.cmd --prefix verification run check
npm.cmd run check
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo check --locked --manifest-path src-tauri/Cargo.toml --all-targets
cargo clippy --locked --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --locked --manifest-path src-tauri/Cargo.toml
npm.cmd run desktop:build -- -- --locked
```

- 开发调试用 `npm.cmd run dev`。开发服务仅监听本机 1420 端口，普通浏览器不提供原生工作台。
- 使用内嵌界面用 `.\src-tauri\target\release\smartsole.exe`。目标机需 WebView2，无需 Node、Rust、Python、C 工具链或开发服务器。本命令生成单机可执行文件，离线安装和升级验收见 #17。
- 默认数据目录为 `%LOCALAPPDATA%\io.github.weber-5.smartsole`。只有明确保存设置才写入 `preferences.json`。可用 `SMARTSOLE_DATA_DIR` 指定专用绝对目录，WebView2 使用其下的 `webview`。不要把个人数据和诊断结果推到仓库。

## 真实桌面验收

先确认当前构建符合 [verify-smartsole](.cursor/skills/verify-smartsole/SKILL.md) 的隔离要求。下列命令指向上一步实际生成的程序，验收器独立创建数据目录和 WebView2 配置，以隐藏窗口运行。脚本不会自动构建程序。

```powershell
$env:SMARTSOLE_VERIFY_EXE = (Resolve-Path -LiteralPath .\src-tauri\target\release\smartsole.exe).ProviderPath
$env:SMARTSOLE_VERIFY_VERSION = (Get-Content -Raw package.json | ConvertFrom-Json).version
$env:SMARTSOLE_VERIFY_ISOLATED = '1'
try {
    npm.cmd --prefix verification run desktop -- run all
} finally {
    Remove-Item -LiteralPath Env:SMARTSOLE_VERIFY_EXE,Env:SMARTSOLE_VERIFY_VERSION,Env:SMARTSOLE_VERIFY_ISOLATED
}
```

检查输出中的 `artifacts/verification/<运行编号>/result.json`、`doctor-*.json`、`events.jsonl`、PNG、ARIA 和偏好文件回读。桌面回归覆盖空目录启动、WebView 离线重载、窗口大小、页面和键盘、外观取消与跨进程保存、正常退出和隔离清理。环境自检和无设备回归均不能证明鞋垫实测通过。

## GitHub 依赖与停等复核

开工前登录 GitHub CLI，执行 `npm.cmd --prefix verification run gate`，再按 [AGENTS.md](AGENTS.md) 复核目标票及全部评论。每票推送后核对 main，完成开发票才可关票。遇到任一已就绪的人工票即停止，保留人工票、原生依赖和标签。

执行 `npm.cmd --prefix verification test` 可复核以下离线规则用例。它们只测试选票逻辑，不写 GitHub，不接入鞋垫。

| 情况 | 必须得到的结果 |
| --- | --- |
| #1–#3 已完成，#4 开放且缺少用户实测确认 | 返回 STOP #4，即使指定 #17 也不能改领 |
| #4 仅被关闭，未提供有效确认，或明确写了实测未通过 | 返回 STOP #4，禁止启动 #5 |
| 用户在关票后才补写通过声明，或使用重新打开前的确认 | 声明无效，仍停在实测节点 |

命令返回 2 表示停等，3 表示无法核实，均须说明阻塞并停止。用户亲自核实、留存脱敏证据并按完成状态关票后，才可重新核对依赖。不得用测试夹具充当真实硬件结果。
