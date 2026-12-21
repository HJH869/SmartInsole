# Smartsole 测试地图

## 当前状态

先在仓库根目录执行 `npm.cmd --prefix verification ci`、`npm.cmd --prefix verification run check` 和 `npm.cmd --prefix verification run gate`。自检证明工具和阻塞规则可用，不能代替应用或实机测试。

## Windows 桌面用例

按 [Launch](../SKILL.md#launch) 绑定内嵌本地资源的独立实例后执行。未绑定时必须返回 WAITING_FOR_APP。

| 功能 | 需要实现的用户路径 | 绑定后的命令 |
| --- | --- | --- |
| [startup](startup.md) | 空目录、无设备、重载与退出 | `npm.cmd --prefix verification run desktop -- run startup` |
| [navigation](navigation.md) | 五个工作区、设备管理两个入口、键盘 | `npm.cmd --prefix verification run desktop -- run navigation` |
| [serial](serial.md) | Windows 实际端口、刷新、参数与恢复预设 | `npm.cmd --prefix verification run desktop -- run serial` |
| [receiver](receiver.md) | 离线原文核对、足侧与单位、错误行恢复，不连接硬件 | `npm.cmd --prefix verification run desktop -- run receiver` |
| [sampling](sampling.md) | 串口留样方式、实物标记指引、元数据限制、无源禁用 | `npm.cmd --prefix verification run desktop -- run sampling` |
| [bluetooth](bluetooth.md) | 真实 BLE 扫描、取消、重载与扫描中退出，不自动连接 | `npm.cmd --prefix verification run desktop -- run bluetooth` |
| [settings](settings.md) | 外观设置、取消、保存及重启回读 | `npm.cmd --prefix verification run desktop -- run settings` |
| [graphics](graphics.md) | 基础图形、中文路径、独立配置及离线重载 | `npm.cmd --prefix verification run desktop -- run graphics` |

## 维护和取证

每个入口分别记录动作和结果。后续开发按真实控件、实际结构和版本校对脚本，补齐本次新增功能。尚未实现的入口列为待验证，不能提前报通过。证据按运行编号保存在 `artifacts/verification/`。首次真实启动须核对隔离、进程、版本、目录、原生返回的实例标识和证据留存。
