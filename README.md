# Akari-Lite

**Akari Native 0.3.1** 是一个面向 Windows x64 的英雄联盟客户端助手，基于 League Akari 1.5.1 的部分功能独立重写。业务逻辑使用 Rust，界面使用 Slint，运行时无需 Electron、Node.js 或 WebView2。

| 功能 | 说明 |
| --- | --- |
| 对局与选人 | 自动接受对局、可见队友战绩、进入加载阶段后按客户端可见信息查询对手 |
| 选人助手 | 英雄推荐、攻略、收藏优先级和公共备战席候选。开局手选，支持在独立小窗中指定目标 |
| 战绩查询 | 每人最近 50 场、已查询玩家缓存、筛选、标签和单局详情 |
| 打野分析 | 开野路线、首抓时间区间、分路倾向和资源习惯。分析结果取决于历史时间线样本 |
| 桌面工具 | 系统托盘、奖励领取、消息预览与游戏内发送 |

本仓库发布 0.3.1 源码和离线测试。程序与可执行文件沿用 **Akari Native** 名称。使用说明见 [使用说明.txt](使用说明.txt)，体积和验证记录见 [0.3.1 报告](docs/0.3.1/验证结果.md)。

## 从源码构建

在 Windows 10 或 11 x64 上，准备 PowerShell 7、Rust 1.96 或更新版本的 MSVC 工具链、Visual Studio C++ 生成工具及 Windows SDK。打包另需 7-Zip，并让 `7z.exe` 可从 PATH 调用。

```powershell
git clone https://github.com/77malong/Akari-Lite.git
Set-Location Akari-Lite
cargo fetch --locked --target x86_64-pc-windows-msvc
.\tests\run.ps1
.\scripts\package.ps1
```

首次运行 `cargo fetch` 需要联网。测试和打包脚本使用锁定版本及本地缓存。打包后在 `release/Akari-Native-0.3.1-Win-x64/` 运行 `Akari-Native.exe`。显卡驱动不兼容时可用同目录下的 `兼容启动.cmd`。

请避免同时运行多个会自动接受对局或换人的助手。请遵守游戏和设备的使用规则。程序使用独立的本地设置、消息和玩家备注文件，在公共电脑上使用后请留意个人数据。

## 开发与测试

- 日常改动后运行 `.\tests\run.ps1`，无需游戏客户端。
- UI 变更后运行 `.\tests\run.ps1 -Full`，通过独立的离线测试程序回放默认与兼容渲染。
- 发行前运行 `.\scripts\verify.ps1`，覆盖不同缩放比例、打包与解压校验。

[测试目录](tests/README.md)包含脱敏样本、单元测试和界面回放。普通构建和测试无需 V6 源码。测试代码、样本、截图和调试文件不进入发行包。

| 目录 | 内容 |
| --- | --- |
| [src](src) | 客户端交互、对局状态、战绩分析、窗口和托盘 |
| [ui](ui) | Slint 界面和运行所需的资源 |
| [crates/akari-word](crates/akari-word) | Windows 中文分词和缓存 |
| [vendor](vendor) | 本地依赖、资源与许可文件 |
| [scripts](scripts) | 构建、依赖声明和打包检查 |

## 来源与致谢

- [League Akari 1.5.1](https://github.com/LeagueAkari/LeagueAkari/tree/v1.5.1) 的分析逻辑、交互参考和部分素材，见 [MIT 许可](vendor/AKARI-LICENSE)。
- [winer/lcu](https://github.com/sunerpy/winer/tree/05240c15bfb9d3f2143d2036360b4a46802a4f15) 提供客户端通信支持，见 [许可](vendor/lcu/LICENSE)。
- [Slint](https://slint.dev) 负责界面渲染。[Parley Engine](vendor/parley_engine/AKARI.md) 包含本项目的 Windows 分词适配，保留上游 [MIT](vendor/parley_engine/LICENSE-MIT) 和 [Apache-2.0](vendor/parley_engine/LICENSE-APACHE) 许可。
- 图标来源与第三方组件说明见 [图标许可](vendor/icons-MIT) 和 [声明生成脚本](scripts/notices.ps1)。打包时生成 `THIRD-PARTY.txt`。

本项目与 Riot Games 无隶属关系，相关游戏名称、图像和商标归其各自权利人所有。
