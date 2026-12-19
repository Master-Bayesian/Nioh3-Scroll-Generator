# 《仁王3》RenoDX 原生 SDR 管线插件 — 版本变更记录 (Changelog)

---

## v1.3.0 (2026-12-18)
### 新增功能
- **6 套工业界标准色调映射底图（`Neutral Base`）**：在 `Scene LUT` 模块中扩展为 6 档有公开论文/规范依据的色调映射曲线，搭配调低 `Scene LUT Strength` 可呈现不同电影/3A 写实风格：
  1. `NeuTwo`（自然中性，默认）
  2. `AgX`（Blender 电影色彩科学，高光柔和滚降）
  3. `ACES`（ACES 1.3 RGC + RRT + ODT，电影与虚幻 3A 标准）
  4. `Gran Turismo`（索尼 Polyphony Digital CEDEC 2017 论文曲线）
  5. `Khronos PBR`（Khronos Group 2024 写实 PBR 中性标准）
  6. `Uncharted 2`（John Hable GDC 2010 经典游戏胶片曲线）
- **版本变更记录**：正式在一键安装包内附带本《版本变更记录.md》。

### 合规与开源说明
- 本插件基于 **MIT 协议**的 `clshortfuse/renodx` 二次修改编译，所有新增色调映射均来自 `renodx` 自带库或公开学术论文/公有领域标准公式，**未复制任何 GPL-3.0 协议项目（如 Skyrim Community Shaders）的源码或资产**。

---

## v1.2.0 (2026-12-17)
### 新增与优化
- **怪物大招红光保护（`Emissive Red Protect`）**：利用 LUT 前原始线性 HDR 亮度区分普通漫反射血池与高强度自发光怪物红光攻击，提供 `Off / Strong (0.8) / Balanced (1.4) / High Only (2.5)` 4 档保护，护眼不耽误抓妖反。
- **全中文鼠标悬停注释**：为全部 6 组独立开关和所有 23 个调节滑块加上通俗易懂的中文悬停说明与推荐区间。

---

## v1.1.0 (2026-12-17)
### 新增与修复
- **6 组模块独立开关架构**：`LUT Control`、`Pre-LUT Shadow Protection`、`SDR Color Grading`、`Chroma Suppress`、`Bloom & Flare Control`、`Post Effects` 各自独立开关，关闭即 100% 透传原版，方便游戏内实时 A/B 对比。
- **P0 ~ P4 全套画质管线改造**：
  - 统一普通场景与妖界/血池场景的主/次 LUT 权重；
  - 新增高纯度红 + 紫双通道选择性压制；
  - 新增 LUT 前近黑细节保护（`Shadow Toe EV`）；
  - 新增 Bloom 峰值软上限（防战斗爆闪）与独立镜头光斑（`Lens Flare Strength`）控制。
- **一键安装与卸载包**：新增 `一键安装.bat` / `一键卸载还原.bat` + 手动安装兜底文件夹，修复 Windows PowerShell 5.1 下离线盘符崩溃与单路径数组解包问题，内置精调「预设 1」。

---

## v1.0.0 (2026-12-17)
- 首次编译发布《仁王3》原生 SDR 管线版 RenoDX 插件：移除强制 HDR10 交换链升级，保留原生 `final_sdr` 避免双重 Gamma 泛白并天然跳过 UI 层。
