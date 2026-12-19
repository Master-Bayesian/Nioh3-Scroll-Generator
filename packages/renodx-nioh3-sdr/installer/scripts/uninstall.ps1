param(
    [string]$GameDir = "",
    [switch]$NonInteractive
)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8

function Write-Info($msg) { Write-Host "[INFO] $msg" -ForegroundColor Cyan }
function Write-Ok($msg)   { Write-Host "[OK]   $msg" -ForegroundColor Green }
function Write-Warn($msg) { Write-Host "[WARN] $msg" -ForegroundColor Yellow }
function Write-Err($msg)  { Write-Host "[ERR]  $msg" -ForegroundColor Red }

function Find-Nioh3Dir($PkgRoot) {
    $candidates = @()
    if ($PkgRoot) {
        $parent = Split-Path -Parent $PkgRoot
        if ($parent) { $candidates += $parent }
        $candidates += $PkgRoot
    }
    $steamPaths = @()
    foreach ($regPath in @('HKCU:\Software\Valve\Steam', 'HKLM:\SOFTWARE\WOW6432Node\Valve\Steam', 'HKLM:\SOFTWARE\Valve\Steam')) {
        $reg = Get-ItemProperty -Path $regPath -ErrorAction SilentlyContinue
        if ($reg) {
            if ($reg.SteamPath)   { $steamPaths += $reg.SteamPath }
            if ($reg.InstallPath) { $steamPaths += $reg.InstallPath }
        }
    }
    foreach ($sp in ($steamPaths | Select-Object -Unique)) {
        try {
            $vdf = [System.IO.Path]::Combine($sp, 'steamapps\libraryfolders.vdf')
            if (Test-Path -LiteralPath $vdf -ErrorAction SilentlyContinue) {
                $raw = Get-Content -LiteralPath $vdf -Raw -ErrorAction SilentlyContinue
                $ms = [regex]::Matches($raw, '"path"\s+"([^"]+)"')
                foreach ($m in $ms) {
                    $lib = $m.Groups[1].Value -replace '\\\\', '\'
                    $candidates += [System.IO.Path]::Combine($lib, 'steamapps\common\Nioh3')
                }
            }
            $candidates += [System.IO.Path]::Combine($sp, 'steamapps\common\Nioh3')
        } catch { }
    }
    try {
        Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Steam App *' -ErrorAction SilentlyContinue | ForEach-Object {
            if ($_.InstallLocation) { $candidates += $_.InstallLocation }
        }
    } catch { }
    $drives = Get-PSDrive -PSProvider FileSystem | Where-Object { $_.Free -ne $null } | Select-Object -ExpandProperty Root
    foreach ($d in $drives) {
        $candidates += @(
            "${d}STEAM\steamapps\common\Nioh3",
            "${d}SteamLibrary\steamapps\common\Nioh3",
            "${d}Program Files (x86)\Steam\steamapps\common\Nioh3",
            "${d}Program Files\Steam\steamapps\common\Nioh3",
            "${d}Games\Nioh3"
        )
    }
    $seen = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
    $found = New-Object 'System.Collections.Generic.List[string]'
    foreach ($c in $candidates) {
        if (-not $c) { continue }
        try {
            $exe = [System.IO.Path]::Combine($c, 'Nioh3.exe')
            if (Test-Path -LiteralPath $exe -ErrorAction SilentlyContinue) {
                $resolved = (Resolve-Path -LiteralPath $c).Path.TrimEnd('\')
                if ($seen.Add($resolved)) {
                    $found.Add($resolved)
                }
            }
        } catch { }
    }
    return $found.ToArray()
}

function Prompt-ManualGameDir {
    Write-Info "即将弹出文件选择框，请选择 Nioh3.exe（若未弹窗，可在下方直接拖入 Nioh3.exe 或粘贴路径）..."
    try {
        $chosen = Select-Nioh3ExeDialog
        if ($chosen) { return $chosen }
    } catch { }
    $inputPath = Read-Host "请直接把 Nioh3.exe 或游戏文件夹拖到本窗口后按回车（留空取消）"
    if (-not $inputPath) { return "" }
    $inputPath = $inputPath.Trim().Trim('"')
    if (Test-Path -LiteralPath $inputPath -PathType Leaf) {
        return Split-Path -Parent $inputPath
    }
    return $inputPath
}

function Select-Nioh3ExeDialog {
    Add-Type -AssemblyName System.Windows.Forms
    $dlg = New-Object System.Windows.Forms.OpenFileDialog
    $dlg.Title = "请选择 Nioh3.exe"
    $dlg.Filter = "Nioh3.exe|Nioh3.exe|可执行文件 (*.exe)|*.exe"
    $dlg.CheckFileExists = $true
    if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
        return Split-Path -Parent $dlg.FileName
    }
    return ""
}

Write-Host "==========================================================" -ForegroundColor White
Write-Host "  《仁王3》RenoDX 原生 SDR 管线插件 — 一键卸载与还原" -ForegroundColor White
Write-Host "==========================================================" -ForegroundColor White
Write-Host ""

$proc = Get-Process -Name 'Nioh3' -ErrorAction SilentlyContinue
if ($proc) {
    Write-Err "检测到《仁王3》(Nioh3.exe) 正在运行，请先完全退出游戏后再卸载！"
    exit 1
}

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$pkgRoot   = Split-Path -Parent $scriptDir

if (-not $GameDir) {
    $hits = @(Find-Nioh3Dir -PkgRoot $pkgRoot)
    if ($hits.Count -eq 1) {
        $GameDir = [string]$hits[0]
        Write-Info "自动检测到游戏目录：$GameDir"
    } elseif ($hits.Count -gt 1) {
        Write-Warn "检测到多个 Nioh3 目录："
        for ($i = 0; $i -lt $hits.Count; $i++) {
            Write-Host "  [$($i + 1)] $($hits[$i])"
        }
        if (-not $NonInteractive) {
            $pick = Read-Host "请输入编号（1-$($hits.Count)），或直接回车手动选择"
            $idx = 0
            if ([int]::TryParse($pick, [ref]$idx) -and $idx -ge 1 -and $idx -le $hits.Count) {
                $GameDir = [string]$hits[$idx - 1]
            } else {
                $GameDir = Prompt-ManualGameDir
            }
        }
    } else {
        Write-Warn "未在默认路径中找到 Nioh3.exe，请手动指定位置："
        if (-not $NonInteractive) { $GameDir = Prompt-ManualGameDir }
    }
}

if (-not $GameDir -or -not (Test-Path -LiteralPath ([System.IO.Path]::Combine($GameDir, 'Nioh3.exe')))) {
    Write-Err "未选择有效的《仁王3》目录（未找到 Nioh3.exe），操作已取消。"
    exit 1
}

# Remove installed files
$toRemove = @('dxgi.dll', 'renodx-nioh3-sdr.addon64', 'ReShade.ini', 'ReShade.log')
foreach ($f in $toRemove) {
    $p = Join-Path $GameDir $f
    if (Test-Path $p) {
        Remove-Item -Path $p -Force
        Write-Ok "已移除：$f"
    }
}

# Restore latest backup if present
$latestBackup = Get-ChildItem -Path $GameDir -Directory -Filter '_backup_renodx_sdr_*' -ErrorAction SilentlyContinue |
    Sort-Object Name -Descending | Select-Object -First 1

if ($latestBackup) {
    Write-Info "发现安装前备份：$($latestBackup.Name)，正在还原..."
    $backupFiles = Get-ChildItem -Path $latestBackup.FullName -File | Where-Object { $_.Name -ne 'manifest.json' }
    foreach ($bf in $backupFiles) {
        Copy-Item -Path $bf.FullName -Destination (Join-Path $GameDir $bf.Name) -Force
        Write-Ok "已还原原文件：$($bf.Name)"
    }
} else {
    Write-Info "未发现安装前备份，已彻底清理为原版状态。"
}

Write-Host ""
Write-Host "==========================================================" -ForegroundColor Green
Write-Host "  卸载与还原完成！" -ForegroundColor Green
Write-Host "==========================================================" -ForegroundColor Green
