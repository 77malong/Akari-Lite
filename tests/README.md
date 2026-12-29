# Akari Native 离线测试

在 Akari-Native 目录运行 PowerShell 7。日常改动后执行第一条命令即可。

| 命令 | 用途 |
| --- | --- |
| `.\tests\run.ps1` | 运行 Rust 单元测试、V6 数据对照和中英文排版测试，无需启动界面或游戏 |
| `.\tests\run.ps1 -Full` | 加跑默认渲染和软件渲染的离线界面回放 |
| `.\tests\run.ps1 -AllScales` | 在 Full 基础上加跑 125% 和 150% 的默认渲染 |
| `.\tests\run.ps1 -UiOnly` | 单独重跑两种渲染的界面回放 |
| `.\tests\run.ps1 -UiOnly -Optimized` | 使用 portable 编译优化，只运行默认与兼容渲染回放。首次编译耗时较长，日常无需运行 |
| `.\tests\run.ps1 -Screenshots` | 跑完整回放并保存各步骤的图片。可与 -AllScales 同用 |
| `.\scripts\package.ps1` | 构建发行程序并验证两个压缩包 |
| `.\scripts\verify.ps1` | 先跑全部测试和缩放，再构建和检查发行包 |

脚本使用 Rust、MSVC、Windows SDK 及已缓存的 Cargo 依赖。首次编译和界面改动后的重新编译需要时间，缓存保留在 `.build/opt031/tests`。测试报告在 `.build/opt031/reports`，包含 unit.log、各渲染方式与缩放比例的 status.txt。优化构建的回放报告在其 portable 子目录。只有编译优化一致时才比较滚动耗时，取帧过程包含离屏截图，不能换算成实际游戏帧率。失败时脚本返回错误。只在需要从旧版 TypeScript 算法更新对照值时加 `-RefreshReference`，该选项另需原版源码、Node 和 Lite 的 tsx。

## 覆盖范围

- `unit/` 测试选人、公开备战席、换人失败恢复、队友缓存、战绩、打野、标签、奖励、发送和中英文分词及短中文片段的缓存边界。业务测试使用实际模块，测试入口由 Rust 的 `cfg(test)` 控制。
- `fixtures/` 包含合成的十人对局、时间线、客户端回放数据和对照结果。战绩样本来自原工作区 League Akari 1.5.1 的 `src/shared/test-fixtures/api/snapshots/2026-05-16-tencent-hn10/lcu/match-history`，选人回放来自 `诊断资料/V6-界面回放结果.json`。公开的样本用虚构值替换了账号、昵称、玩家与对局编号及日期，保留空标识、对局顺序和相对时间线。普通测试无需相邻的源码和诊断资料目录。
- `ui/runner.rs` 是独立的 Cargo 测试目标，复用正式程序的 Slint 页面、状态同步与窗口事件。它只在测试构建中可用。回放启动屏幕外的测试窗口及隔离的托盘图标，只向自己的窗口派发事件，禁用客户端监听和全局快捷键。它不能验证真实服务器的响应、排队或争抢结果。
- `package.ps1` 检查发行清单、程序内的测试入口、样本标记和旧词典特征，并将解压后的每个文件与打包源文件逐项核对 SHA-256。检查词典使用的是锁定版本 ICU4X 2.4.0 的特征，升级依赖时需要更新。

发行版只打包程序、兼容启动脚本、说明和第三方声明。测试代码、测试程序、对局数据、截图、报告和调试文件都留在工作区。
