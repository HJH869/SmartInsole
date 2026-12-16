# 设置、取消和跨进程保存

实验员在外观设置中选择主题，取消操作应放弃草稿，保存后重启应用应保留选择。

## Sub-features

- `settings-open` 侧栏打开设置对话框。
- `settings-discard` 取消、关闭按钮、Escape 都不能把草稿写入磁盘。
- `settings-save` 依次保存浅色、跟随系统和深色。
- `settings-restart` 使用同一隔离目录重新启动，核对深色设置和新实例。

## How to get to it (user POV)

- 点击侧栏底部「设置」，选择「浅色」「深色」或「跟随系统」。
- 选择「取消」、右上角「关闭设置」、Escape 或「保存」。从左下角退出并重新启动以检查持久性。

## Driving it with Smartsole Desktop

Preconditions:

- Windows 内嵌构建已就绪。打开设置前无外观偏好。
- 已按技能 Launch 绑定实际可隔离的桌面构建，初始目录为空且可写，不借用日常用户配置。

- **取消。** 执行 `npm.cmd --prefix verification run desktop -- run settings`。自动打开设置、选择浅色并分别通过三种方式取消。仍应跟随系统，焦点回到设置，目录中无偏好文件。
- **保存。** 同一命令逐个选择并保存三种外观，核对窗口实际配色、新版字标资源和独立数据目录中的 `preferences.json`，不产生采集记录。
- **重启。** 同一命令通过退出按钮关闭第一个实例，使用同一隔离配置启动第二个实例，确认实例标识改变、保存的深色单选项仍被选中。
- **证据。** 检查 `20-draft`、`21-cancel` 至 `23-cancel`、`24-saved-*`、`25-restart`，另有 `saved-*.json` 实际内容快照和两份 doctor 结果。

## Gotchas

- 系统主题可能已经是深色。仅看颜色容易误判，需核对被选中的单选项与磁盘值。
- 第二次必须重启原生进程，刷新页面不算。不要给测试预写偏好来强行通过。
