# Resolve explicit private inputs without modifying a user's normal editor checkout.
$ErrorActionPreference="Stop"
if ($PSVersionTable.PSVersion.Major -lt 7) { throw "PowerShell 7 is required" }
function Get-CombatResearchPath([string]$Name,[string]$Kind="Container") {
    $value=[Environment]::GetEnvironmentVariable($Name)
    if (!$value -or ![IO.Path]::IsPathFullyQualified($value) -or
        !(Test-Path -LiteralPath $value -PathType $Kind)) {
        throw "Set $Name to an existing absolute $Kind path. See research/pc30101_combat/README.md."
    }
    return (Resolve-Path -LiteralPath $value).Path
}
$KB=Split-Path -Parent $PSScriptRoot
$WC=Get-CombatResearchPath "DLC2_WC"
$GS=Get-CombatResearchPath "DLC2_GAMEROOT"
$OP=Get-CombatResearchPath "DLC2_OP"
$PY=Get-CombatResearchPath "DLC2_PYTHON" "Leaf"
$env:DLC2_ARCHIVE=Get-CombatResearchPath "DLC2_ARCHIVE"
$env:DLC2_REA_ARCHIVE=Get-CombatResearchPath "DLC2_REA_ARCHIVE"
$env:DLC2_ARCH=Get-CombatResearchPath "DLC2_ARCH"
$env:DLC2_OLD=Get-CombatResearchPath "DLC2_OLD"
if (!$env:DLC2_BUILD_ROOT) { $env:DLC2_BUILD_ROOT=Get-CombatResearchPath "NIOH3_BUILD_ROOT" }
$BLD=Get-CombatResearchPath "DLC2_BUILD_ROOT"
$WORK=Join-Path $BLD 'deliverables/pc30101-combat-replay'
$Replay=Join-Path $WORK 'replay-30101'
$env:NIOH3_BUILD_ROOT=Join-Path $WORK 'fixture-temp'
$env:CARGO_TARGET_DIR=Join-Path $env:NIOH3_BUILD_ROOT 'build-cache/quality-target'
$env:NIOH3_NO_AUTO_PRUNE='1'
$env:CARGO_NET_OFFLINE='true'
$env:PYTHONDONTWRITEBYTECODE='1'
$env:PYTHONUTF8='1'
$env:PYTHONIOENCODING="utf-8"
$env:DLC2_RESEARCH=$Replay
$env:NIOH3_PC30001_EXECUTABLE=Join-Path $GS 'Nioh3.exe'
$VerifiedLauncher=Join-Path $WC 'tools/run_python_tests.ps1'
if ((Get-FileHash -Algorithm SHA256 -LiteralPath $VerifiedLauncher).Hash -ne "4F7590120F45919080D705D275A745E14D4B63633DC862D1C67CAE80064DF987") {throw "Unverified launcher"}
if ((Get-FileHash -Algorithm SHA256 -LiteralPath $env:NIOH3_PC30001_EXECUTABLE).Hash -ne '0C72E515813D2DA37F52497D124803A3172E9D3B2829075795505C81C40A5F06') { throw "Unsupported game image" }
if ((git -C "$WC" rev-parse HEAD) -ne '9a6dcdf39733e44ef1a7061832dee6fbdcc5075b') {throw "Expected the pinned research worktree"}
$env:TMP=Join-Path $env:NIOH3_BUILD_ROOT 'test-temp'
$env:TEMP=$env:TMP
foreach ($folder in @($env:TEMP,"$Replay/records","$Replay/logs","$Replay/rolls")) {
    $null=[IO.Directory]::CreateDirectory($folder)
}
[System.Diagnostics.Process]::GetCurrentProcess().PriorityClass="BelowNormal"
Set-Location -LiteralPath $WC
