# Akari Native 离线测试

在 Akari-Lite 目录运行 PowerShell 7。日常改动后执行第一条命令即可。

| 命令 | 用途 |
| --- | --- |
| `.\tests\run.ps1` | 运行 Rust 单元测试、V6 数据对照和中英文排版测试，无需启动界面或游戏 |
| `.\tests\run.ps1 -Full` | 加跑默认渲染和软件渲染的离线界面回放 |
| `.\tests\run.ps1 -AllScales` | 在 Full 基础上加跑 125% 和 150% 的默认渲染 |
| `.\tests\run.ps1 -UiOnly` | 单独重跑两种渲染的界面回放 |
| `.\tests\run.ps1 -UiOnly -Optimized` | 使用 portable 编译优化，只运行默认与兼容渲染回放。首次编译耗时较长，日常无需运行 |
| `.\tests\run.ps1 -Screenshots` | 跑完整回放并保存各步骤的图片。可与 -AllScales 同用 |
| `.\scripts\package.ps1 -NoUpload` | 仅在本地构建发行程序并验证两个压缩包 |
| `.\scripts\verify.ps1 -NoUpload` | 先跑全部测试和缩放，再构建和检查发行包 |

在有本机发布配置的工作区，去掉 `-NoUpload` 会在打包成功后上传 7z 并从固定网址校验。仅运行 `tests/run.ps1` 不会发布。Linux 上可用 `python3 -B tests/publish.py` 在临时目录模拟损坏、重复发布、旧版本、同版本重打和校验失败后的回滚，无需访问网站。

界面回放会实测单人蓝队、五人蓝队、单人红队和双队第一排卡片的底边位置，并检查单人卡片内部滚动。加 `-Screenshots` 可在各缩放比例的报告目录中查看 `live-solo.png`。

脚本使用 Rust、MSVC、Windows SDK 及已缓存的 Cargo 依赖。首次编译和界面改动后的重新编译需要时间，缓存保留在 `.build/opt031/tests`。测试报告在 `.build/opt031/reports`，包含 unit.log、各渲染方式与缩放比例的 status.txt。优化构建的回放报告在其 portable 子目录。只有编译优化一致时才比较滚动耗时，取帧过程包含离屏截图，不能换算成实际游戏帧率。失败时脚本返回错误。

日常测试直接使用已有的对照数据。只有用旧版 TypeScript 算法更新 `tests/reference.json` 时才加 `-RefreshReference`。该选项会读取工作区的 `参考资料/V6/源码`，另需 Node.js 和项目内的 `.build/node_modules/tsx`。

## 覆盖范围

- `unit/` 测试选人、公开备战席、换人失败恢复、队友缓存、战绩、打野、标签、奖励、发送和中英文分词及短中文片段的缓存边界。业务测试使用实际模块，测试入口由 Rust 的 `cfg(test)` 控制。
- `fixtures/` 包含合成的十人对局、时间线、客户端回放数据和对照结果。战绩样本来自原工作区 League Akari 1.5.1 的 `src/shared/test-fixtures/api/snapshots/2026-05-16-tencent-hn10/lcu/match-history`，选人回放来自 `诊断资料/V6-界面回放结果.json`。公开的样本用虚构值替换了账号、昵称、玩家与对局编号及日期，保留空标识、对局顺序和相对时间线。普通测试无需相邻的源码和诊断资料目录。
- `ui/runner.rs` 是独立的 Cargo 测试目标，复用正式程序的 Slint 页面、状态同步与窗口事件。它只在测试构建中可用。回放启动屏幕外的测试窗口及隔离的托盘图标，只向自己的窗口派发事件，禁用客户端监听和全局快捷键。它不能验证真实服务器的响应、排队或争抢结果。
- `package.ps1` 检查发行清单、程序内的测试入口、样本标记和旧词典特征，并将解压后的每个文件与打包源文件逐项核对 SHA-256。检查词典使用的是锁定版本 ICU4X 2.4.0 的特征，升级依赖时需要更新。

发行版只打包程序、兼容启动脚本、说明和第三方声明。测试代码、测试程序、对局数据、截图、报告和调试文件都留在工作区。

## 打野历史回测

在项目目录用 PowerShell 7 运行。正常单元测试不接触游戏客户端。读取历史和回测都需要显式运行。

| 命令 | 用途 |
| --- | --- |
| `pwsh -NoProfile -File .\tests\jungle\window.ps1` | 复用本机匿名记录，逐场对比 0.3.2 至 0.3.6 和固定下路，离线生成四份报告 |
| `pwsh -NoProfile -File .\tests\jungle\window.ps1 -Probe` | 对比本机客户端和同区腾讯战绩分页，打印去重和顺序检查结果 |
| `pwsh -NoProfile -File .\tests\jungle\window.ps1 -CheckClient` | 通过正式查询路径验证一位近期可见打野。断言以有 50 场以上战绩和充分打野样本为前提 |
| `pwsh -NoProfile -File .\tests\jungle\window.ps1 -Collect` | 保留本机上次样本副本，读取近期已完成对局里至多 12 名可见打野的历史，再离线回测 |
| `pwsh -NoProfile -File .\tests\jungle\backtest.ps1` | 只读本地已脱敏的历史记录，若有与快照校验值匹配的坐标复核标签则使用它们 |
| `pwsh -NoProfile -File .\tests\jungle\backtest.ps1 -Coordinates` | 用独立的窄兵线坐标范围评估，剔除边界事件 |
| `pwsh -NoProfile -File .\tests\jungle\backtest.ps1 -Collect` | 从已登录的本机客户端读取本人近期已完成的峡谷对局及其中可见打野的历史，重新生成本机样本并回测 |

脚本读取 `.build/jungle-200/sample.json`。同目录的 `report.json` 复现旧版，`forecast.json` 记录分路、60/180 秒窗口、24 野刀和组合命中，`clock035.json` 记录自动分时、旧版分时表、固定下路、早期协同及分时概率误差。每名玩家另外保留一页 50 场用于评分，每个预测点最多使用此前 200 场。普通模式不读取游戏账号。只在显式指定上述联网参数时读取当前客户端或同区战绩服务。新增的 `context036.json` 按预测时点截断本局事件，另列早期等级和补刀的模拟结果。用 `node tests/jungle/uncertainty.cjs --context` 可按玩家重采样。详见 [0.3.6 回测](../docs/0.3.6/回测.md)、[0.3.5 回测](../docs/0.3.5/回测.md) 和 [0.3.4 回测](../docs/0.3.4/回测.md)。

旧版脚本的离线输入在 `.build/jungle-replay/series.json`。每个数组代表一个匿名玩家，内部按新到旧排列，保留最近 50 场中的原始序号和前 15 分钟必要字段。采集时可通过进程环境变量 `AKARI_PAST_MATCHES` 补充本人的历史对局编号，逗号分隔。只使用客户端返回的公开可见数据，会核对当前账号参赛身份。快照没有账号名、账号标识或真实比赛编号。不要将本地快照加入 Git 或发行包。

可选 `review.json` 内的 `sig` 记录快照 SHA-256，`labels` 按玩家及其倒序场次逐项排列。把 1:30 到 14:00 打野参与的击杀按时间排序，T、M、B 加从 1 起的序号表示首次线上参杀的分路与事件号。减号表示没有可确认的线上参杀，问号表示无法判清的边界，排除在分路评估之外。标注先于预测评分。没有对应标注时只使用坐标评估。

结果输出到同目录的 `review-report.json` 或 `coordinates-report.json`。旧版读取器在 `jungle/baseline031.rs`，结果仍由 V6 的 165 条对照值验证。新版读取器和界面共用 `src/jungle.rs`、`src/scouting.rs`。两版均先预测再读取目标局结果，每人至少需要 5 条较早且完整的打野记录。详见 [0.3.2 回测](../docs/0.3.2/回测.md)。
