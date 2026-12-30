# Akari-Lite

**Akari Native 0.3.7** 是一个面向 Windows x64 的英雄联盟客户端助手，基于 League Akari 1.5.1 的部分功能独立重写。业务逻辑使用 Rust，界面使用 Slint，运行时无需 Electron、Node.js 或 WebView2。

| 功能 | 说明 |
| --- | --- |
| 对局与选人 | 自动接受对局、可见队友战绩、进入加载阶段后按客户端可见信息查询对手。单队时保留双队的卡片高度 |
| 选人助手 | 英雄推荐、攻略、收藏优先级和公共备战席候选。开局手选，支持在独立小窗中指定目标 |
| 战绩查询 | 每人最近 50 场、已查询玩家缓存、筛选、标签和单局详情 |
| 打野分析 | 最多回看 200 场，估计 24 野刀时段、起步与换边、早期协同和分路。峡谷对局自动跟随游戏时间，2–5 分钟看首次线上参杀，5–14 分钟看新交战。可选记分板与公开事件修正，实验功能默认关闭 |
| 桌面工具 | 系统托盘、奖励领取、消息预览与游戏内发送 |

本地开发版本为 0.3.7，含源码和独立离线测试。程序与可执行文件沿用 **Akari Native** 名称。使用说明见 [使用说明.txt](使用说明.txt)，验证记录见 [0.3.6 本局修正回测](docs/0.3.6/回测.md)、[0.3.5 自动跟随回测](docs/0.3.5/回测.md)、[0.3.4 分时推演回测](docs/0.3.4/回测.md)、[0.3.3 扩展战绩回测](docs/0.3.3/回测.md)、[0.3.2 回测](docs/0.3.2/回测.md) 和 [0.3.1 报告](docs/0.3.1/验证结果.md)。

## 从源码构建

在 Windows 10 或 11 x64 上，准备 PowerShell 7、Rust 1.96 或更新版本的 MSVC 工具链、Visual Studio C++ 生成工具及 Windows SDK。打包另需 7-Zip。新克隆的项目默认使用系统安装的 Rust 和 PATH 中的 `7z.exe`。

```powershell
git clone https://github.com/77malong/Akari-Lite.git
Set-Location Akari-Lite
cargo fetch --locked --target x86_64-pc-windows-msvc
.\tests\run.ps1
.\scripts\package.ps1
```

首次运行 `cargo fetch` 需要联网。测试和打包脚本使用锁定版本及本地缓存。打包后在 `release/Akari-Native-0.3.7-Win-x64/` 运行 `Akari-Native.exe`。显卡驱动不兼容时可用同目录下的 `兼容启动.cmd`。

已有本地工具的工作区会优先使用项目内的 `.build/rustup`、`.build/cargo` 和 `.build/node_modules/7zip-bin`。如需在 PowerShell 里手动执行 Cargo 命令，先运行 `. .\scripts\env.ps1`。这些工具和缓存不提交到 Git，也不放入发行包。

请避免同时运行多个会自动接受对局或换人的助手。请遵守游戏和设备的使用规则。程序使用独立的本地设置、消息和玩家备注文件，在公共电脑上使用后请留意个人数据。

## 开发与测试

- 日常改动后运行 `.\tests\run.ps1`，无需游戏客户端。
- UI 变更后运行 `.\tests\run.ps1 -Full`，通过独立的离线测试程序回放默认与兼容渲染。
- 发行前运行 `.\scripts\verify.ps1`，覆盖不同缩放比例、打包与解压校验。

## 推送后自动打包

[Windows 构建记录](https://github.com/77malong/Akari-Lite/actions/workflows/windows.yml)中每次推送生成一份按提交区分的便携包，保留 14 天。Windows 任务并行运行离线测试和打包检查。推送不会自动改动 Cargo.toml 中的版本号，也不会为每个提交创建 GitHub Release。

只有本仓库 `main` 的最新提交在两项检查都通过后才更新固定下载地址。其他分支和标签只生成构建包。在 Actions 页面也能手动重跑。部署任务不会检出仓库代码，只接收本次构建的 7z 和校验值。发布失败时查看 `Publish verified 7z` 的日志。

服务器端的 [受限接收程序](scripts/receive.py) 和 [发布程序](scripts/publish.py) 由管理员独立安装，推送不会替换服务器上的程序。SSH 账号只接收指定格式的压缩包。部署使用仅允许 main 的 `akari-production` 环境，依赖环境密钥 `AKARI_SSH_HOST`、`AKARI_SSH_KEY`、`AKARI_HOST_KEY` 和 `AKARI_DOWNLOAD_URL`。仓库不包含这些值。

## 本地发布便携包

默认只生成本地文件。工作区根目录存在本机配置 `akari-native.publish.json` 时，`.\scripts\package.ps1` 和 `.\scripts\verify.ps1` 在校验通过后自动发布 7z。临时只做本地构建可加 `-NoUpload`。仅运行测试或 Cargo 编译不会发布。包名读取 Cargo.toml 的版本，打包时会核对 Windows 文件版本，避免复用旧程序。

配置只包含 `sshAlias` 和 `downloadUrl`，分别指向本机 OpenSSH 别名和 HTTPS 的 `/akari` 路径。SSH 使用本机密钥和已信任的主机记录。配置、工具、测试和密钥均不进入发行包。下载服务器需预先配置 Nginx，通过 `/srv/akari-downloads/current.7z` 提供下载，文件名取自链接实际指向的版本。服务器使用 Python 3、curl 和本地 HTTPS 校验。

新包上传到临时文件，校验后在服务器上原子替换当前链接。已发布较新版本时会拒绝旧版本覆盖。源站 HTTPS 校验失败自动回退。随后打包机从公网校验文件名和 SHA-256，失败时明确报错并保留本地成品。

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
