# RenoDX Native SDR Add-on for Nioh 3 (`packages/renodx-nioh3-sdr`)

基于开源项目 [`clshortfuse/renodx`](https://github.com/clshortfuse/renodx)（MIT License）改造的《仁王3》（Nioh 3, PC, DirectX 12）原生 SDR 管线接管插件（v1.3.0），后续将与 Nioh 3 Scroll Generator / Studio 桌面端深度集成。

## 核心能力

- **原生 SDR 通道直出，完全跳过 UI 层**：移除强制 HDR10 交换链升级，不替换 UI 合成之后的 `final_sdr_0xA7517351`，彻底避免双重 Gamma 泛白，血条/菜单/字幕 100% 保持原样。
- **6 组独立调试开关（位掩码零额外 cbuffer 成本，`ShaderInjectData` 严格保持 88 字节 / 22 DWORD）**：
  1. **LUT Control**：统一普通场景与妖界/血池场景的主/次 LUT 权重，支持 **6 套工业界标准色调映射底图**（`NeuTwo` / `AgX` / `ACES 1.3 RGC+RRT+ODT` / `Gran Turismo` / `Khronos PBR Neutral` / `Uncharted 2`）。
  2. **Pre-LUT Shadow Protection**：LUT 前近黑趾部保护（改善死黑，锁住纯黑不发灰）。
  3. **SDR Color Grading**：曝光、Gamma、高光、阴影、对比度、饱和度、高光饱和度、Blowout、Flare 9 项调色。
  4. **Chroma Suppress + Emissive Red Protect**：高纯度红/紫双通道选择性压制，并利用 LUT 前原始线性 HDR 亮度保护高强度自发光怪物红光攻击（不耽误抓妖反）。
  5. **Bloom & Flare Control**：全局泛光强度、Bloom 峰值软上限（防战斗爆闪）与独立镜头光斑（`g_tLensFlareMap`）控制。
  6. **Post Effects**：FilmGrain、Vignette、RCAS Sharpness。
- **全中文鼠标悬停提示 + 一键安装/卸载脚本**：附带 `installer/` 一键安装、自动备份与还原脚本、手动安装兜底及精调「预设 1」模板。

## 目录结构

```text
packages/renodx-nioh3-sdr/
├── README.md                  # 本说明
├── CHANGELOG.md               # 版本变更记录（v1.0.0 ~ v1.3.0）
├── 安装与设置说明书.md          # 玩家使用与全部 23 项参数详解
├── build.cmd                  # 本地编译脚本（VS 2022 Build Tools + Windows SDK + Python）
├── shaders.py                 # 5 个目标着色器编译与嵌入脚本
├── deploy-sdr.cmd             # 本地开发覆盖部署脚本
├── nioh3-sdr.patch            # 基于上游 clshortfuse/renodx 的完整补丁
├── src/                       # 修改后的 src/games/nioh3 完整 C++ / HLSL 源码
└── installer/                 # 一键安装/卸载脚本与默认 Preset #1 配置（不含二进制）
```

## 从源码编译

1. 克隆上游 `https://github.com/clshortfuse/renodx`（补丁头注明了基准 commit）至 `renodx/` 目录并初始化子模块；
2. 将本目录 `src/` 覆盖至 `renodx/src/games/nioh3/`（或直接对上游执行 `git apply nioh3-sdr.patch`）；
3. 在具备 Visual Studio 2022 Build Tools（MSVC x64）、Windows SDK（FXC/DXC）与 Python 3 的环境下运行 `build.cmd`；
4. 编译产物位于 `build/renodx-nioh3-sdr.addon64`。

## 开源许可与合规说明

- 本模块基于 **MIT 协议**的 `clshortfuse/renodx` 开发；所有内置色调映射曲线均来自 `renodx` 自带 MIT 库或公开发表的学术论文/公有领域标准公式。
- 本模块**未复制任何 GPL-3.0 协议项目（如 Skyrim Community Shaders）的源码或二进制资产**。
- 为保持仓库整洁并遵守第三方分发规范，Git 仓库内不包含 `dxgi.dll`（ReShade 6.9.0 Full Add-on Support，BSD 3-Clause）与编译产出的 `.addon64` 二进制文件，发布打包时请参考 `installer/payload/README.txt`。
