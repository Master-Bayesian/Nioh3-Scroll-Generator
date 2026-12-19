本目录在 Git 仓库中仅保留配置文件模板（ReShade.ini）。
打包发布一键安装包前，请将以下两个二进制文件放入本目录：
1. renodx-nioh3-sdr.addon64  —— 运行上级目录 build.cmd 编译生成的产物
2. dxgi.dll                  —— 从 ReShade 官网 (https://reshade.me) 下载 Full Add-on Support 安装器，
                                提取其中的 ReShade64.dll 并重命名为 dxgi.dll
