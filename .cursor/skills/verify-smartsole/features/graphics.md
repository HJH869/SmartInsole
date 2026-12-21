# Windows 图形降级及交付

## Sub-features

- `graphics-basic` 图形受限时仍能访问基础工作台与设备页。
- `graphics-reload` 中文独立目录、精简 PATH、离线重载和退出。

## How to get to it (user POV)

Windows x64 已安装 WebView2。在程序路径后加 `--basic-graphics` 启动，检查侧栏的「基础图形模式」提示，打开设备管理和历史记录。

## Driving it with Smartsole Desktop

Preconditions:

- 已选定仓库内的真实构建并核实隔离契约。运行 `npm.cmd --prefix verification run desktop -- run graphics`。
- 检查 60–62 截图、两个进程和独立 WebView2 配置。WebGL2 不可用，二维 Canvas 可用。工作区可以切换，离线重载后没有新试次。
- Windows 离线安装与升级另在一次性 Windows 系统中验证，保留版本、文件摘要与检查结果。禁止在日常用户配置上跑卸载测试。

## Gotchas

- 基础图形模式仍需 WebView2。运行可执行文件不代表安装、升级、卸载和离线运行库分支全部通过。
