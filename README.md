# 独脚踏鞴工作室

**简体中文** | [English](README.en.md)

> 在一款 Windows 桌面应用中搜索、添加、修改并保护《仁王3》绘卷。

[![最新版本](https://img.shields.io/github/v/release/Master-Bayesian/Nioh3-Scroll-Generator?display_name=tag&sort=semver)](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/latest)
![平台](https://img.shields.io/badge/platform-Windows%20x64-2563eb)
![桌面框架](https://img.shields.io/badge/desktop-Tauri%202-24c8db)

独脚踏鞴工作室（Ippon-Datara Studio）是面向《仁王3》PC 版玩家的桌面工具箱。它可以按照游戏规则搜索绘卷、添加选中的结果、修改已有绘卷，并通过自动验证的备份帮助你从改动中恢复存档。

当前版本基于 **Tauri 2**，只需下载一个免安装 EXE，双击即可运行；唯一的系统依赖是 Microsoft Edge WebView2 Runtime，现代 Windows 通常已经自带。

[下载最新版本](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/latest)
· [查看当前发布说明](packaging/release-notes.md)

## 0.8.22 本地预览

公开稳定版仍为 [0.8.21](docs/product/releases/v0.8.21.md)。[本地候选版](docs/product/releases/v0.8.22.md)在添加新装备时支持跨装备搜索词条，并修正了 PC 3.0.2.0 新绘卷的数值。增加修罗血玉时，可通过快捷入口同步更新相关计数。

在「装备与物品」中打开「配装」，可查看战斗准备、导出配装或审阅导入内容。备份存档后，每次可准备一类缺失物品。直接穿戴、应用或写入预设尚未开放，称号进度仍为只读。

## 0.8.21 更新回顾

在已验证的 PC 3.x 环境中，绘卷编辑器可以只读规划最短重洗路线，列出并列方案，也可随时取消。达到搜索上限时，仍可能存在其他路线。PC 2 保留单步预测。

同名词条会显示可用的数值范围和区别信息。外观设置可关闭默认开启的六档稀有度颜色，也可按 5% 调整字号（80%–150%）。装备编辑会区分铁匠铺恩宠和自然掉落。称号进度页可直接审阅威望点数修改，称号本身仍只读。一键配装尚未开放。

## 能做什么

### 搜索符合游戏规则的绘卷

直接描述你想要的结果，不必手工遍历 Seed。搜索条件包括：

- 主效果和副效果，以及词条数值门槛；
- 恩宠；
- 敌人、合法的敌人组合，以及受支持低手敌人的“地狱附身”状态；
- 特殊规则、地形、等级和尝试次数设置；
- 绘卷类型、周目和稀有度。

搜索结果依据已经还原的游戏规则生成，并在显示前重放验证。你还可以预览已知绘卷 ID、比较结果、收藏候选、把候选加入购物车，并准确选择要添加的绘卷。

### 添加选中的绘卷

受支持的结果既可以在游戏内实时添加，也可以回到标题界面或关闭游戏后写入存档。每次添加前，应用都会检查当前游戏和存档状态、创建并验证备份，然后记录本次操作。需要回退时，可以在备份页面恢复已验证的备份。

发行版 **不需要** Cheat Engine、Python、Node.js 或 Electron。兼容性与安全检查已经包含在应用内；遇到不受支持的游戏版本或存档状态时，操作会停止，而不会猜测性写入。

### 修改已经拥有的绘卷

绘卷编辑器可以自动发现本地存档，并在应用改动前让你复核。它支持修改可持久保存的基础字段和效果槽、调整剩余尝试次数，以及删除选中的绘卷。

修改或删除存档内的绘卷时，回到标题界面即可，不必关闭游戏；每次写入前都会自动备份。

本地效果编辑刻意不限制组合，但任意修改并不会自动变成符合游戏生成规则、适合分享的绘卷。其他玩家会根据绘卷 Seed 重新生成效果；如果你需要标准结果，请使用合法搜索与添加流程。

敌人、地形、特殊规则和尝试次数上限等任务详情属于临时运行时改动。应用会明确标出临时状态，并提供停止与恢复操作。

### 自动备份与恢复存档

每次受支持的写入都会先创建并验证备份。你可以在“备份”页面按账号和存档槽查看备份、打开对应目录、恢复选中的备份，或把应用创建的备份移入回收站。恢复旧备份前，应用还会再次保存当前存档作为检查点。

自动备份是一层安全保障，但仍建议你另外保留长期存档副本。

## 快速开始

1. 从[最新版本页面](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/latest)下载名称类似 `Nioh3Studio-<版本>-win-x64.exe` 的文件。
2. 把 EXE 放在你希望保留的位置，双击运行，不需要安装或手动解压。
3. 下次使用时直接打开同一个 EXE。
4. 在语言选项中选择简体中文、English 或日本語。
5. 进行任何游戏或存档操作前，先阅读状态信息并按应用内提示操作。

运行要求：

- Windows x64
- Microsoft Edge WebView2 Runtime
- 使用游戏连接或本地存档解析功能时，需要受支持的《仁王3》PC 版本：
  - **当前 DLC2 版本：** `PC v3.00.02`（`3.0.2.0`）已完成受控实机写入与全新进程冷重载验收（保留可执行文件指纹校验与各项安全门禁；原生绘卷生成仍保持禁用）；`PC v3.00.01`（`3.0.1.0`）仍保留 `pc_v3_00_01_live_write_unaccepted` 提示，尚未完成实机写入验收。两者离线生成、规则表加载与 GPU 融合搜索（PC3 ABI v3）均基于已校验的游戏可执行文件与档案。
  - **历史 PC 2.x 版本（DLC2 之前）：** `PC v2.00.02`、`PC v2.01`（`2.0.1.0`）与 `PC v2.02`（`2.0.2.0`）。

程序会自动准备并校验运行所需的缓存，旧缓存有数量和体积限制。你的设置与存档备份会独立保留。

### 从旧版本升级

从旧版迁移时，下载并运行新的免安装 EXE 即可。应用每次启动都会自动检查更新；发现新版本时会询问是否更新，也可以在“设置 → 检查更新”中手动检查。应用内更新会验证签名并替换这个 EXE；新版本启动成功后自动清理旧版本与下载缓存。

## 一个简单的使用流程

1. **搜索：**选择效果或任务条件，开始搜索并检查完整预览。
2. **整理：**收藏有用的结果，或加入购物车进行比较和批量选择。
3. **添加：**选择游戏内实时添加，或回到标题界面后添加到存档，然后复核操作。
4. **修改：**使用绘卷编辑器调整你已经拥有的本地绘卷。
5. **恢复：**需要检查或回退存档时，打开备份页面。

## 重要边界

- 搜索和本地生成本身不能证明每张绘卷都能通过正常在线流程传播到另一个账号。
- 本地效果修改会保存在你的机器上，但接收者会根据标准 Seed 字段重新生成效果。
- 临时任务详情覆盖不会写入永久绘卷数据。
- 游戏连接功能受版本限制，不要绕过“不受支持的游戏版本”警告。
- 关闭应用前，请让正在进行的搜索或存档操作正常完成，或在应用内取消。

## 更多工作室工具

独脚踏鞴工作室不会止步于当前的绘卷功能。更多工具正在开发中；暂时不可用的“即将推出”入口是有意保留的。新工具会在用户流程和安全边界得到验证后再写入这里。

## 许可与第三方声明

本项目以 [GNU 通用公共许可证第 3 版（GPL-3.0）](LICENSE) 发布：可以自由使用、修改和再发布，但发布修改版时必须同样以 GPL-3.0 公开源码。第三方软件的许可条款与署名见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。

## 帮助与诊断

报告问题时，请打开**设置 → 复制日志**，把复制的详情和当时正在进行的操作一起提交。运行日志有大小限制，并会自动轮换。

此前未能稳定复现的实时添加和标题存档报告已结束本轮跟进；如再次遇到，请同时提供本次存档和日志，以便根据实际现场处理。

- [提交 GitHub Issue](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/issues)
- QQ 群：`1106302479`
- 作者：MasterBayesian、Saber_Li

按游戏版本整理的逆向与验收记录（见[文档目录](docs/README.md)）：

- **当前 PC 3.x（DLC2）：**[PC v3.00.01（3.0.1.0）](docs/knowledge/versions/pc-v3.00.01/README.md) · [PC v3.00.02（3.0.2.0）](docs/knowledge/versions/pc-v3.00.02/README.md)
  - 机制与数值手册：[绘卷与装备生成规则](docs/knowledge/versions/pc-v3.00.01/scroll-and-equipment-generation.md) · [绘卷掉落/画龙点睛/添画/合轴](docs/knowledge/versions/pc-v3.00.01/scroll-painting-and-rarity.md) · [神宝词条与强化/地狱武技](docs/knowledge/versions/pc-v3.00.01/ethereal-weapons-and-gear-rules.md) · [恩宠/难行石/饰品限定武技](docs/knowledge/versions/pc-v3.00.01/dlc2-endgame-tables-and-graces.md) · [战斗与伤害机制](docs/knowledge/versions/pc-v3.00.01/combat-damage-mechanics.md) · [PC 2.02→3.0.x 改动对比](docs/knowledge/versions/pc-v3.00.01/pc202-to-pc30001-combat-diff.md) · [套装与套装+](docs/knowledge/versions/pc-v3.00.01/set-bonus-and-set-bonus-plus.md)
- **历史 PC 2.x（DLC2 之前）：**[PC v2.00.02](docs/knowledge/versions/pc-v2.00.02/README.md) · [PC v2.01（2.0.1.0）](docs/knowledge/versions/pc-v2.01/README.md) · [PC v2.02（2.0.2.0）](docs/knowledge/versions/pc-v2.02/README.md)

功能说明见[功能目录](docs/product/FEATURES.md)。
