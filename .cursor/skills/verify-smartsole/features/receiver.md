# 双足主机协议诊断

## Sub-features

- `receiver-offline` 只读核对操作员粘贴的文本，不产生连接、接收时钟、实测文件或正式试次。
- `receiver-live` 需真实 RF-BM-2642。L/R 共用端口，按原始标识独立显示各脚信号、时刻和接收频率。

## How to get to it (user POV)

「设备管理」→「串口」→「核对串口文本」。粘贴完整文本行，核对两侧数值和错误信息。切换到真实连接时通过「串口」和「实时监测」查看原始量。

## Driving it with Smartsole Desktop

Preconditions:

- 使用绑定的真实桌面构建和空配置。执行 `npm.cmd --prefix verification run desktop -- run receiver`。
- 测试使用 `verification/fixtures/rf-bm-2642.txt` 中两条硬件说明书示例。只经过离线文本入口，逐格核对符号、FSR0–5、电池和足侧。错误行不移位，回复不计样本，关闭后清空草稿。核对 50–52 截图、ARIA 和事件记录。
- 实物使用普通桌面实例。先连接主机串口，再给单侧上电，核对带标签行和电池电压，重复另一侧。两脚在线分别核对接收频率，断开一侧检查陈旧读数隐藏。实测结果随 T04 记录。

## Gotchas

- 粘贴文本统一换行，原始 CRLF 边界、过长行与半行恢复另由 Rust 覆盖。文档行不能证明实物方向、通道位置或并发能力。
