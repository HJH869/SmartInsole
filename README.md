# Smartsole 4.0

面向 Windows 11 x64 的智能鞋垫工作台。应用使用 Rust、Tauri 2、Vue 3 与严格 TypeScript。当前支持离线工作台、外观偏好、双足主机串口诊断与 BLE 通知留样。原始量按硬件说明解读，足侧和点位仍需实物核验，当前不生成正式试次。Three.js 用于后续足部姿态和动捕骨架。

[技术设计](技术文档.md) · [任务和进度](https://github.com/Weber-5/SmartInsole/milestones) · [工作约定](AGENTS.md) · [验收地图](.cursor/skills/verify-smartsole/features/README.md)

## 蓝牙原始留样

[T04 实物任务](https://github.com/Weber-5/SmartInsole/issues/4) 需要本人操作鞋垫。在正常桌面程序中留样，**不要使用自动验收的临时目录**。自动验收结束后该目录会被清理。

1. Windows 开启蓝牙。先只给一只鞋垫上电，避免接收器或其他客户端抢占。启动 `src-tauri\target\release\smartsole.exe`，从「设备管理」选择「蓝牙」。
2. 点击「扫描设备」。每次约 12 秒，也可中途取消。对照广播名、标识末四位和实物，确认后选中设备并点击「连接设备」。应用不自动连接。若不能分辨，关闭其他鞋垫，重新扫描。
3. 等待服务发现。选择设备实际提供的「通知特征」并点击「订阅通知」。展开「查看实际 UUID 与句柄」记下服务、特征和模式。FFE0 / FFE1 仅作候选。观察「原始通知预览」的接收时间、通知序号和非空字节是否持续变化。无通知时检查供电、是否支持直连或是否被占用，必要时取消订阅再选另一特征。
4. 按实物选择「待核验足侧」，填写硬件与固件版本，未知可留空。保持空载，点「开始本地留样」，自动写入空载标记。保持几秒，让本段收到非空通知。
5. 预先定好六个实物位置的顺序，例如从足跟到前掌，同排约定从内侧到外侧。按下第 1 点的同时点「标记按下第 1 点」，保持几秒。松开时点「标记松开第 1 点」，空载几秒。依次做到第 6 点。标记数字只表示物理操作次序，不能直接当作 P1–P6。
6. 最后松开后继续等待数秒，点「停止并保存」。等到「已保存并回读」，记下样本代号。用「打开留样目录」查看文件。若提前停止、掉线或通知间断，请保留故障片段，重新留一份完整记录。
7. 断开，换另一只单独重复。再尝试反序重连、同时连接并分别订阅。确认重连后的代次变化。分别观察、按压、标记并保存，记录能否区分两个来源。不支持并发或某侧未测通时说明实际限制，不能把单路数据复制为双脚。

**本地证据**　默认放在 `%LOCALAPPDATA%\io.github.weber-5.smartsole\diagnostics`，以界面显示的位置为准。一个文件只属于一个来源、连接代次和订阅。每行一个 UTF-8 JSON 对象。

| 内容 | 核对方式 |
| --- | --- |
| `header` | 样本代号、工作台实例、本次运行内的来源代号、代次、特征 UUID 与句柄、通知或指示、硬件和固件版本、待核验足侧。重启应用或设备私有地址变化后重新辨认来源 |
| `notification` | 每次通知单独一行，`length` 对应完整的 `hex`，`subscriptionSeq` 为本地订阅顺序。界面仅展示每条前 256 字节，文件保留全部。没有设备采样时刻、设备序号或业务帧推断 |
| `marker` | 自动空载、六组按下和松开，`step` 依次为 0–12。各行都有 `recordNo`、主机单调相对时间 `rxNs` 和主机日历时间 `unixMs`。不同进程的单调时间不能直接比较 |
| `end` | 计数、每段有无字节、5 秒静默诊断、顺序异常及文件状态。同步后按 SHA-256 回读。文件回读通过仅证明写入内容一致 |

`T04-<代号>.jsonl` 供人工检查，`.incomplete.jsonl` 是已回读但不完整的片段，`.partial` 是未确认文件。真实文件、蓝牙地址、姓名与本机路径禁止贴到公开 Issue。在开发会话说明样本位置、物理顺序、版本、可用特征、每脚结果、重连与并发限制。用户本人核对通过后按 [AGENTS.md](AGENTS.md) 留下脱敏确认并关闭人工票。未通过则保留打开。

## 双足串口主机

1. 打开「设备管理」，插入接收器后点「刷新端口」，通过设备管理器和实物标识核对端口。蓝牙虚拟串口与 USB 接收器会分开标注。切勿按端口号或连接顺序判断足侧。
2. 默认 512000 bit/s、8 数据位、无校验、1 停止位、无流控。可更改并恢复预设。点「连接串口」后核对驱动实际接受的值。若占用，先关闭其他串口工具。若配置失败，核对驱动和设备资料。
3. 给鞋垫上电。主机与鞋垫连接约 4 秒后应输出 L / R 开头的 14 字段行。在「设备管理」或「实时监测」查看各侧接收频率、帧数、六路原始电压、六轴 IMU 和电池电压。足侧标签仍需逐脚核验，5 秒静默仅供诊断，不据此推算丢包率。
4. 「关闭预览」清空显示缓存，继续接收和计数。要释放端口或更换接收器，请点「断开串口」。重连产生新代次。连接、预览和关闭都不生成试次。

未接设备时，可点击「核对串口文本」粘贴已有的完整文本行。该入口只做本地离线检查，无设备连接、收包时间或实测结论。说明书中的[示例文本](verification/fixtures/rf-bm-2642.txt)只能用于离线回归。

### 逐脚采样率

主机仅向最后连接的鞋垫转发命令。**请逐只设置。** 不需要改频时可跳过本步骤，程序不会在连接时自动发送命令。

1. 断开串口，确认另一只鞋垫断电。只保留目标鞋垫供电，再使用 4.0 预设连接主机。核对报文足侧与实物。
2. 展开「逐脚采样率」，勾选单脚供电确认，点击「查询采样率」并记下设备确认值。默认值 100 Hz 仅为输入建议。
3. 如需调整，输入 1–100 之间的整数，查询成功后 30 秒内点击「设置采样率」并确认写入。掉电保持。收到匹配回执后可重新查询，重启目标鞋垫再次核实。另一脚必须单独重新连接和设置。
4. 同一串口代次出现过双侧、设备状态未知、应答错配或超时，先排除其他连接，断开再重连。调频回复无法证明两只鞋垫同时生效。不要把实际接收频率作为设备配置读回值。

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
- 使用内嵌界面用 `.\src-tauri\target\release\smartsole.exe`。目标机需 WebView2，无需 Node、Rust、Python、C 工具链或开发服务器。
- 默认数据目录为 `%LOCALAPPDATA%\io.github.weber-5.smartsole`。只有明确保存设置才写入 `preferences.json`。可用 `SMARTSOLE_DATA_DIR` 指定专用绝对目录，WebView2 使用其下的 `webview`。不要把个人数据和诊断结果推到仓库。

### Windows x64 离线交付

开发机完成 npm 依赖安装后，运行以下命令。首次打包需联网取得 NSIS 和 Microsoft WebView2 独立安装程序。核对包内文件使用 7-Zip（非默认安装位置请设置 `SMARTSOLE_7ZIP` 为 7z.exe 的绝对路径）。

```powershell
npm.cmd run windows:package
npm.cmd --prefix verification run windows:bundle
```

1. 将 `artifacts/windows/<版本>/` 中的安装包和 `SHA256SUMS.txt` 一同交接。在目标机用 `Get-FileHash -Algorithm SHA256` 核对安装包。包内是 x64 应用和 WebView2 完整运行库安装程序。打包会写入 NSIS 类型标记，交接目录的单文件程序取自包内。
2. 双击 `Smartsole_<版本>_x64-setup.exe`，按当前用户安装。若系统已有 WebView2 可直接运行单文件 `smartsole.exe`。Smartsole 测试版自身尚未做发布者签名。实验机需具备主机对应的 USB 串口驱动，电脑直连另需已开启的低功耗蓝牙适配器和系统权限。安装包不替换硬件驱动。
3. 若 Windows 图形驱动异常，执行 `.\smartsole.exe --basic-graphics` 强制关闭 GPU 加速和 WebGL。工作台仍可离线使用，侧栏显示基础图形提示。两种模式使用各自的 WebView2 配置，共用应用数据目录。
4. 升级前先结束留样、备份数据并退出应用。安装较新版本后核对原位置与文件。普通卸载不选择删除应用数据。不要使用清除应用数据参数，不要在安装目录内保存研究记录。

仓库的 [Windows 离线交付检查](.github/workflows/windows-offline.yml) 只能手动触发。默认分别构建新旧版本，再交给另一台临时 Windows x64 虚拟机。可指定 `packages_run` 复测同一工作流在 main 构建且尚未过期的同版本安装包，日志以原包提交和摘要为准。安装器和应用仅从系统 PATH 启动，按程序限制出站网络，并用 WebView 离线重载复核。检查中文目录、重启、升级、卸载及隔离保留文件的摘要。验证工具本身需要 Node 和 GitHub 通信。仅在一次性虚拟机执行安装/卸载脚本。真实试次保留由 T19 另验。

本机使用普通用户终端运行桌面验收。[WebView2 对管理员进程的限制](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/security#recommended-privilege-level-for-webview2-host-applications)会使环境变量中的调试端口失效。托管虚拟机使用校验过摘要的 [gsudo 便携版](https://github.com/gerardog/gsudo/releases/tag/v2.6.1) 降至普通用户完整性级别运行验收器和桌面应用。该工具不随应用分发。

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

检查输出中的 `artifacts/verification/<运行编号>/result.json`、`doctor-*.json`、`events.jsonl`、PNG、ARIA 和偏好文件回读。桌面回归覆盖空目录启动、WebView 离线重载、窗口大小、页面和键盘、串口枚举及参数、BLE 扫描和取消、外观取消与跨进程保存、正常退出和隔离清理。`all` 和 `bluetooth` 会实际扫描附近广播，需已开启的 BLE 适配器，不会选中或连接任何广播设备。单独运行 `startup`、`navigation`、`serial` 或 `settings` 不会扫描蓝牙。环境自检和无鞋垫回归均不能证明实物验证通过。

## GitHub 依赖与停等复核

开工前登录 GitHub CLI，执行 `npm.cmd --prefix verification run gate`，再按 [AGENTS.md](AGENTS.md) 复核目标票及全部评论。每票推送后核对 main，完成开发票才可关票。遇到任一已就绪的人工票即停止，保留人工票、原生依赖和标签。

执行 `npm.cmd --prefix verification test` 可复核以下离线规则用例。它们只测试选票逻辑，不写 GitHub，不接入鞋垫。

| 情况 | 必须得到的结果 |
| --- | --- |
| #1–#3 已完成，#4 开放且缺少用户实测确认 | 返回 STOP #4，即使指定 #17 也不能改领 |
| #4 仅被关闭，未提供有效确认，或明确写了实测未通过 | 返回 STOP #4，禁止启动 #5 |
| 用户在关票后才补写通过声明，或使用重新打开前的确认 | 声明无效，仍停在实测节点 |

命令返回 2 表示停等，3 表示无法核实，均须说明阻塞并停止。用户亲自核实、留存脱敏证据并按完成状态关票后，才可重新核对依赖。不得用测试夹具充当真实硬件结果。
