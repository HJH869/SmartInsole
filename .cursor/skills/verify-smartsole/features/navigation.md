# 切换工作区与检查设备入口

用户从侧栏或实时监测页快捷入口检查设备，在不产生采集数据的前提下切换工作区。

## Sub-features

- `nav-shortcut` 从「查看设备」进入设备管理。
- `nav-sidebar` 逐一检查五个侧栏按钮、主标题和选中状态。
- `nav-keyboard` 聚焦步态分析按钮后按 Enter，验证与点击相同。
- `nav-empty` 页面切换和重载不生成试次。

## How to get to it (user POV)

- 「实时监测」右上角的「查看设备」与侧栏「设备管理」均可进入设备页。
- 侧栏「步态分析」「IMU 姿态」「历史记录」「实时监测」可点击，或聚焦后使用键盘。

## Driving it with Smartsole Desktop

Preconditions:

- Windows 内嵌构建已就绪，位于实时监测页。
- 已按技能 Launch 绑定实际可隔离的桌面构建，未连接鞋垫，历史数据为空。

- **两个设备入口。** 执行 `npm.cmd --prefix verification run desktop -- run navigation`。自动依次操作「查看设备」及侧栏「设备管理」。两条路径均应出现左右鞋垫和两个未连接状态。
- **切换。** 同一命令检查其余侧栏入口，依次出现「暂无步态数据」「等待惯性数据」「暂无实验记录」「等待连接鞋垫」，每次只有一个当前页。
- **键盘。** 同一命令聚焦「步态分析」并按 Enter，回到「实时监测」并重载。原生实例不能变化，不能生成试次。
- **证据。** 核对 `10-navigation` 至 `15-navigation`、`16-keyboard` 截图与 ARIA，按 `events.jsonl` 复查入口顺序和空目录。

## Gotchas

- 侧栏标题和页面标题相同，使用带名称的 button 和 main，而非全局文本或点击坐标。
- 有一个设备入口成功不能替代另一个入口。这里不扫描或订阅蓝牙设备。
