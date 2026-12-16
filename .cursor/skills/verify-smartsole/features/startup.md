# 启动、重载与正常退出

从无设备的空目录进入实时监测页，核对身份、断开状态和退出结果。

## Sub-features

- `startup-empty` 打开离线桌面程序并确认左右鞋垫均未连接。
- `startup-reload` 重载后保留同一原生工作台，无隐式试次。
- `startup-exit` 通过用户界面正常退出并释放端口。

## How to get to it (user POV)

- 启动 Smartsole，默认进入「实时监测」。
- 重载窗口，再用左下角「退出 Smartsole」关闭应用。

## Driving it with Smartsole Desktop

Preconditions:

- 使用嵌入前端的 Windows x64 构建。外观默认为跟随系统。
- 已按技能 Launch 绑定实际可隔离的桌面构建，独立配置目录初始为空，WebView2 可用。

- **启动。** 执行 `npm.cmd --prefix verification run desktop -- run startup`。首屏应有工作区导航、五个按钮、「未连接设备」「尚未开始采集」「等待连接鞋垫」，两侧显示「未连接」。
- **重载。** 同一次运行将被测 WebView 设为离线后重载，核对资源来源、原生实例与进程未变、当前页仍为实时监测，数据目录没有新试次。
- **窗口。** 查看 `03-layout-*` 与布局日志，最小尺寸、宽矮窗口、设计稿尺寸和原始尺寸均应无溢出。检查未显示虚构读数或保存成功。
- **退出。** 同一次运行点击「退出 Smartsole」。退出码 0，未强制终止，端口关闭。
- **证据。** 对比 `01-start` 及 `02-reload` 的截图和 ARIA，读取 `doctor-1.json`、`events.jsonl` 和 `result.json`。

## Gotchas

- 只打开 Vite 页面或仅有进程存活不能通过。无法确认原生快照、端口归属或目标版本时应停止。
- 当前无设备状态不能证明驱动已经识别真实设备。接入设备后另增实机路径，不要删除无设备基线。
