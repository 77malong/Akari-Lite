# Akari Native 的 Windows 排版适配

本目录来自本地 Cargo 缓存的 parley_engine 0.12.0，原仓库为 [linebender/parley](https://github.com/linebender/parley/tree/6e1143dda817360dd3a2a64f9133c6e5dfabd881/parley_engine)。保留原作者和许可文件。Cargo.toml 和 src/analysis.rs 是本地修改文件。补丁仅在 Akari Native 的 Cargo 工作区启用，原始依赖缓存保持原样。

Windows 下用已有的 unicode-segmentation 处理英文、数字和标点，连续汉字交给 crates/akari-word，通过系统目录里的 ICU 做本机中文分词。短中文片段的边界在渲染线程内按原文复用。每个线程最多缓存 256 条，每条原文最多 64 字节，超过长度的片段直接分词，不写入缓存。精简系统找不到组件时，常用游戏词走小词表，其余汉字按字素处理。断行、字素簇、字形和字体回退继续使用原有引擎。未捆绑中文与日文共享词典，也未捆绑泰语、老挝语、高棉语和缅甸语的专用分词词典。其他语言的昵称仍可按系统字体显示。纯汉字无法单凭字符区分中日文，统一按中文处理。

调用接口遵循 [Windows ICU 说明](https://learn.microsoft.com/en-us/windows/win32/intl/international-components-for-unicode--icu-) 和 [ICU4C 字词边界接口](https://unicode-org.github.io/icu-docs/apidoc/released/icu4c/ubrk_8h_source.html)。升级 Parley 后应重新应用或移除补丁，并复跑 tests/unit/text.rs 和 tests/unit/words.rs。
