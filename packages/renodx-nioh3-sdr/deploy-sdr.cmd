@echo off
setlocal
cd /d "%~dp0"
powershell.exe -NoProfile -Command "$ErrorActionPreference='Stop'; $src='build\renodx-nioh3-sdr.addon64'; $dst='C:\STEAM\steamapps\common\Nioh3\renodx-nioh3-sdr.addon64'; if(Get-Process -Name Nioh3 -ErrorAction SilentlyContinue){throw 'Exit Nioh3 first.'}; $hash=(Get-FileHash -LiteralPath $src).Hash; Copy-Item -LiteralPath $src -Destination $dst -Force; if((Get-FileHash -LiteralPath $dst).Hash -ne $hash){throw 'SHA256 mismatch'}; Write-Host 'Installed and verified' $hash"
if errorlevel 1 (
  pause
  exit /b 1
)
pause
