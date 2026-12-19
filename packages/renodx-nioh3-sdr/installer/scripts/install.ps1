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
    # 1. Check parent of package folder first (in case user extracted directly inside game dir)
    if ($PkgRoot) {
        $parent = Split-Path -Parent $PkgRoot
        if ($parent) { $candidates += $parent }
        $candidates += $PkgRoot
    }
    # 2. Check Steam registry (HKCU + HKLM) & libraryfolders.vdf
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
    # 2.5 Check Steam Uninstall registry entries (catches custom folder names)
    try {
        Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Steam App *' -ErrorAction SilentlyContinue | ForEach-Object {
            if ($_.InstallLocation) { $candidates += $_.InstallLocation }
        }
    } catch { }
    # 3. Check mounted filesystem drives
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
    Write-Info "即将弹出文件选择框，请选择 Nioh3.exe（若未弹窗或关闭弹窗，可在下方直接拖入 Nioh3.exe 或粘贴路径）..."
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
Write-Host "  《仁王3》RenoDX 原生 SDR 管线插件 — 一键安装工具" -ForegroundColor White
Write-Host "==========================================================" -ForegroundColor White
Write-Host ""

# 1. Check if Nioh3 is running
$proc = Get-Process -Name 'Nioh3' -ErrorAction SilentlyContinue
if ($proc) {
    Write-Err "检测到《仁王3》(Nioh3.exe) 正在运行，请先完全退出游戏后再重新运行本安装工具！"
    exit 1
}

# 2. Locate payload
$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$pkgRoot   = Split-Path -Parent $scriptDir
$payload   = Join-Path $pkgRoot 'payload'
$filesToDeploy = @('dxgi.dll', 'renodx-nioh3-sdr.addon64', 'ReShade.ini')

foreach ($f in $filesToDeploy) {
    if (-not (Test-Path (Join-Path $payload $f))) {
        Write-Err "安装包不完整，缺少文件：payload\$f"
        exit 1
    }
}

# 3. Locate game directory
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
    Write-Err "未选择有效的《仁王3》目录（未找到 Nioh3.exe），安装已取消。"
    Write-Info "手动安装兜底：直接打开 payload 文件夹，把里面的 3 个文件复制到 Nioh3.exe 同级目录即可。"
    exit 1
}

# 4. Check conflicts (existing dxgi.dll / ReShade.ini / other .addon64)
$existingDxgi = Join-Path $GameDir 'dxgi.dll'
if (Test-Path $existingDxgi) {
    $vi = (Get-Item $existingDxgi).VersionInfo
    $desc = "$($vi.ProductName) $($vi.FileDescription)".Trim()
    if ($desc -notmatch 'ReShade') {
        Write-Warn "目标目录已存在非 ReShade 的 dxgi.dll（信息：$desc），可能是 OptiScaler / Special K / 其他 Mod！"
        Write-Warn "继续安装将自动备份原 dxgi.dll 后覆盖。"
        if (-not $NonInteractive) {
            $ans = Read-Host "是否继续安装？输入 Y 确认，其他键取消"
            if ($ans -notin @('Y', 'y')) {
                Write-Info "已取消安装。"
                exit 0
            }
        }
    } else {
        Write-Info "检测到现有 ReShade dxgi.dll，将先备份后更新。"
    }
}

# 5. Backup existing files
$ts = Get-Date -Format 'yyyyMMdd_HHmmss'
$backupDir = Join-Path $GameDir "_backup_renodx_sdr_$ts"
$backedUp = @()

$checkBackup = @('dxgi.dll', 'ReShade.ini', 'renodx-nioh3-sdr.addon64')
$otherAddons = Get-ChildItem -Path $GameDir -Filter '*.addon64' -ErrorAction SilentlyContinue | Where-Object { $_.Name -ne 'renodx-nioh3-sdr.addon64' }
foreach ($oa in $otherAddons) {
    Write-Warn "发现其他插件 $($oa.Name)，为避免与 SDR 版冲突，将一并移入备份目录。"
    $checkBackup += $oa.Name
}

foreach ($name in ($checkBackup | Select-Object -Unique)) {
    $targetPath = Join-Path $GameDir $name
    if (Test-Path $targetPath) {
        New-Item -ItemType Directory -Force -Path $backupDir | Out-Null
        $isOtherAddon = ($name -like '*.addon64' -and $name -ne 'renodx-nioh3-sdr.addon64')
        if ($isOtherAddon) {
            Move-Item -Path $targetPath -Destination (Join-Path $backupDir $name) -Force
        } else {
            Copy-Item -Path $targetPath -Destination (Join-Path $backupDir $name) -Force
        }
        $backedUp += $name
    }
}

if ($backedUp.Count -gt 0) {
    $manifest = [PSCustomObject]@{
        Timestamp    = $ts
        BackedUp     = $backedUp
        Installed    = $filesToDeploy
    }
    $manifest | ConvertTo-Json | Out-File -FilePath (Join-Path $backupDir 'manifest.json') -Encoding utf8
    Write-Ok "已自动备份 $($backedUp.Count) 个原有文件到：$backupDir"
}

# 6. Copy & verify SHA-256
foreach ($f in $filesToDeploy) {
    $src = Join-Path $payload $f
    $dst = Join-Path $GameDir $f
    Copy-Item -Path $src -Destination $dst -Force
    $h1 = (Get-FileHash $src -Algorithm SHA256).Hash
    $h2 = (Get-FileHash $dst -Algorithm SHA256).Hash
    if ($h1 -ne $h2) {
        Write-Err "文件校验失败：$f"
        exit 1
    }
    Write-Ok "已部署并校验：$f"
}

Write-Host ""
Write-Host "==========================================================" -ForegroundColor Green
Write-Host "  安装成功！" -ForegroundColor Green
Write-Host "==========================================================" -ForegroundColor Green
Write-Host "游戏目录：$GameDir"
Write-Host "1. 请保持 Windows 与游戏内的 HDR 为【关闭】状态。"
Write-Host "2. 启动游戏后按 Home 键打开 RenoDX for Nioh 3 SDR 面板。"
Write-Host "3. 已内置调校好的 Preset #1，启动即生效；切到 Preset: Off 可一键对比原版。"
Write-Host "4. 如需彻底卸载或还原备份，双击运行“一键卸载还原.bat”即可。"
