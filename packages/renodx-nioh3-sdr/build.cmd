@echo off
setlocal
cd /d "%~dp0"
call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" || exit /b 1
if not exist build mkdir build
cl /nologo /std:c++latest /EHsc /MT /Fo:build\embed.obj /Fe:build\embed_file.exe renodx\src\embed_file.cpp || exit /b 1
python shaders.py || exit /b 1
cl /nologo /std:c++latest /utf-8 /bigobj /EHsc /MT /O2 /DWIN32=1 /DNOMINMAX /DNDEBUG /LD /Ibuild /Irenodx\external\reshade /Irenodx\external\gtl\include /Irenodx\external\frozen\include /Irenodx\external\json\include /Irenodx\external\minhook\include /Irenodx\external\Streamline\include /Irenodx\external\Detours\src /Fo:build\addon.obj renodx\src\games\nioh3\addon.cpp /link /OUT:build\renodx-nioh3-sdr.addon64 user32.lib dxgi.lib d3d12.lib d3d11.lib dxguid.lib shell32.lib ole32.lib advapi32.lib || exit /b 1
dumpbin /exports /dependents build\renodx-nioh3-sdr.addon64

