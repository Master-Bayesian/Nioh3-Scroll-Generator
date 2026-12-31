[CmdletBinding()]
param(
    [string]$Python,
    [string]$LuaLibrary,
    [string[]]$TestPath = @('tools/tests'),
    [string[]]$PytestArgument = @('-q'),
    # Run one project Python script in the same prepared environment. This keeps
    # evidence/package tools off ambient Python without duplicating the resolver.
    [string]$ScriptPath,
    [string[]]$ScriptArgument = @(),
    # Cargo has no cache quota or automatic eviction. Fail before a heavy run
    # can fill the build volume; 0 is an explicit lightweight-run override.
    [double]$MinimumFreeGiB = 5.0,
    # Resolve and create the build root, report the environment this run uses
    # and exit before Python starts.
    [switch]$PrintEnvironment
)

$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path -Parent $PSScriptRoot

# One build/test root per host, mirroring tools/tests/cargo_target.py:
# an explicit NIOH3_BUILD_ROOT wins, a local Windows host uses the D: delivery
# volume, and CI, other hosts or a Windows host without a D: drive keep the
# platform temp directory. Explicit CARGO_TARGET_DIR still wins for Cargo. No
# build or test temp may be written to the C: system temp on this host.
$localBuildRoot = 'D:\Nioh3_v080_deliverables'
# Must match PYTHON_TEST_CACHE_NAME in tools/tests/cargo_target.py.
$cargoCacheName = 'python-tests'

function Get-BuildRoot {
    $configured = $env:NIOH3_BUILD_ROOT
    if (-not [string]::IsNullOrWhiteSpace($configured)) {
        return [pscustomobject]@{ Path = [System.IO.Path]::GetFullPath($configured); Dedicated = $true }
    }
    $isCi = (-not [string]::IsNullOrWhiteSpace($env:CI)) -or
        (-not [string]::IsNullOrWhiteSpace($env:GITHUB_ACTIONS))
    $isWindowsHost = if ($null -eq $IsWindows) { $env:OS -eq 'Windows_NT' } else { [bool]$IsWindows }
    if ($isWindowsHost -and -not $isCi) {
        $driveRoot = [System.IO.Path]::GetPathRoot($localBuildRoot)
        if (-not [string]::IsNullOrWhiteSpace($driveRoot) -and
            (Test-Path -LiteralPath $driveRoot -PathType Container)) {
            return [pscustomobject]@{ Path = $localBuildRoot; Dedicated = $true }
        }
    }
    $tempPath = [System.IO.Path]::GetFullPath([System.IO.Path]::GetTempPath())
    return [pscustomobject]@{
        Path      = $tempPath.TrimEnd([char[]]@('\', '/'))
        Dedicated = $false
    }
}

function Get-CargoTargetDirectory {
    param([pscustomobject]$RootInfo)

    $configured = $env:CARGO_TARGET_DIR
    if (-not [string]::IsNullOrWhiteSpace($configured)) {
        return [System.IO.Path]::GetFullPath($configured)
    }
    if ($RootInfo.Dedicated) {
        return (Join-Path (Join-Path $RootInfo.Path 'build-cache') $cargoCacheName)
    }
    return (Join-Path $RootInfo.Path ('nioh3-' + $cargoCacheName + '-target'))
}

# Auto-prune coordination constants shared with tools/tests/cargo_target.py.
$autoPruneCiEnvVars = @('CI', 'GITHUB_ACTIONS', 'TF_BUILD', 'BUILD_BUILDID')
$autoPruneCooldownSeconds = 15 * 60
$autoPruneTimeoutSeconds = 60

function Test-AutoPruneInCi {
    foreach ($name in $autoPruneCiEnvVars) {
        if (-not [string]::IsNullOrWhiteSpace([Environment]::GetEnvironmentVariable($name))) {
            return $true
        }
    }
    return $false
}

function Get-ReparsePointState {
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) {
        return 'Missing'
    }
    try {
        $attr = [System.IO.File]::GetAttributes($Path)
        if (($attr -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) {
            return 'ReparsePoint'
        }
        return 'Normal'
    } catch {
        return 'Error'
    }
}

function Test-PathChainHasReparsePoint {
    param([string]$Path)
    if ([string]::IsNullOrWhiteSpace($Path)) {
        return $true
    }
    try {
        $curr = [System.IO.Path]::GetFullPath($Path)
        $root = [System.IO.Path]::GetPathRoot($curr)
        if ($curr.Length -gt $root.Length) {
            $curr = $curr.TrimEnd([char[]]@('\', '/'))
        }
    } catch {
        return $true
    }
    while ($true) {
        $state = Get-ReparsePointState -Path $curr
        if ($state -eq 'ReparsePoint' -or $state -eq 'Error') {
            return $true
        }
        $parent = [System.IO.Path]::GetDirectoryName($curr)
        if ([string]::IsNullOrWhiteSpace($parent) -or $parent -eq $curr) {
            return $false
        }
        $curr = $parent
    }
}

function Write-CooldownStampAtomically {
    param(
        [string]$TempDir,
        [string]$CooldownPath,
        [double]$EpochSeconds
    )
    if (Test-PathChainHasReparsePoint -Path $TempDir) {
        Write-Warning "Auto-prune aborted: reparse point in temp directory chain: $TempDir"
        return $false
    }
    $existingState = Get-ReparsePointState -Path $CooldownPath
    if ($existingState -eq 'ReparsePoint' -or $existingState -eq 'Error') {
        Write-Warning "Auto-prune aborted: cooldown entry is redirected or unreadable: $CooldownPath"
        return $false
    }
    if ($existingState -eq 'Normal' -and -not (Test-Path -LiteralPath $CooldownPath -PathType Leaf)) {
        Write-Warning "Auto-prune aborted: cooldown entry is not a regular file: $CooldownPath"
        return $false
    }

    $tmpStamp = Join-Path $TempDir ('.prune-cooldown.' + $PID + '.' + [guid]::NewGuid().ToString('N') + '.tmp')
    $payload = [System.Text.Encoding]::UTF8.GetBytes(($EpochSeconds.ToString('F3', [System.Globalization.CultureInfo]::InvariantCulture) + "`n"))
    $fs = $null
    try {
        $fs = [System.IO.File]::Open(
            $tmpStamp,
            [System.IO.FileMode]::CreateNew,
            [System.IO.FileAccess]::Write,
            [System.IO.FileShare]::None
        )
        $fs.Write($payload, 0, $payload.Length)
        $fs.Flush($true)
        $fs.Dispose()
        $fs = $null

        if (Test-PathChainHasReparsePoint -Path $TempDir) {
            Write-Warning "Auto-prune aborted: temp directory chain changed before cooldown replace: $TempDir"
            try { [System.IO.File]::Delete($tmpStamp) } catch {}
            return $false
        }
        $afterState = Get-ReparsePointState -Path $CooldownPath
        if ($afterState -eq 'ReparsePoint' -or $afterState -eq 'Error') {
            Write-Warning "Auto-prune aborted: cooldown entry changed before replace: $CooldownPath"
            try { [System.IO.File]::Delete($tmpStamp) } catch {}
            return $false
        }

        if ($afterState -eq 'Normal') {
            [System.IO.File]::Replace($tmpStamp, $CooldownPath, $null)
        } else {
            [System.IO.File]::Move($tmpStamp, $CooldownPath)
        }
        return $true
    } catch {
        if ($null -ne $fs) {
            try { $fs.Dispose() } catch {}
        }
        try {
            if (Test-Path -LiteralPath $tmpStamp -PathType Leaf) {
                [System.IO.File]::Delete($tmpStamp)
            }
        } catch {}
        Write-Warning "Auto-prune cooldown write failed: $($_.Exception.Message)"
        return $false
    }
}

function Invoke-BuildCacheAutoPrune {
    param(
        [pscustomobject]$RootInfo,
        [double]$RequiredGiB
    )

    if (-not $RootInfo.Dedicated -or $RequiredGiB -le 0 -or $env:NIOH3_NO_AUTO_PRUNE -eq '1') {
        return
    }
    # Always skip auto-prune in CI, even when NIOH3_BUILD_ROOT is explicitly configured.
    if (Test-AutoPruneInCi) {
        return
    }
    $pruneScript = Join-Path $PSScriptRoot 'prune_build_cache.ps1'
    if (-not (Test-Path -LiteralPath $pruneScript -PathType Leaf)) {
        return
    }

    $lockStream = $null
    $lockHeld = $false
    try {
        $fullRoot = [System.IO.Path]::GetFullPath($RootInfo.Path)
        $volumeRoot = [System.IO.Path]::GetPathRoot($fullRoot)
        if ([string]::IsNullOrWhiteSpace($volumeRoot)) {
            return
        }
        if (Test-PathChainHasReparsePoint -Path $fullRoot) {
            Write-Warning "Auto-prune aborted: reparse point in build root path chain: $fullRoot"
            return
        }
        $explicit = $env:NIOH3_AUTO_PRUNE -eq '1'
        if (-not $explicit) {
            $drive = [System.IO.DriveInfo]::new($volumeRoot)
            $requiredBytes = [int64][math]::Ceiling($RequiredGiB * 1GB)
            if ([int64]$drive.AvailableFreeSpace -ge $requiredBytes) {
                return
            }
        }

        $pruneTempDir = Join-Path $fullRoot 'tmp'
        if (Test-PathChainHasReparsePoint -Path $pruneTempDir) {
            Write-Warning "Auto-prune aborted: reparse point in temp directory chain: $pruneTempDir"
            return
        }
        New-Item -ItemType Directory -Path $pruneTempDir -Force | Out-Null
        if (Test-PathChainHasReparsePoint -Path $pruneTempDir) {
            Write-Warning "Auto-prune aborted: temp directory is invalid or redirected: $pruneTempDir"
            return
        }

        $lockPath = Join-Path $pruneTempDir '.prune-lock'
        $cooldownPath = Join-Path $pruneTempDir '.prune-cooldown'

        $lockState = Get-ReparsePointState -Path $lockPath
        if ($lockState -eq 'ReparsePoint' -or $lockState -eq 'Error' -or
            ($lockState -eq 'Normal' -and -not (Test-Path -LiteralPath $lockPath -PathType Leaf))) {
            Write-Warning "Auto-prune aborted: lock entry is not a regular file: $lockPath"
            return
        }
        $cooldownState = Get-ReparsePointState -Path $cooldownPath
        if ($cooldownState -eq 'ReparsePoint' -or $cooldownState -eq 'Error' -or
            ($cooldownState -eq 'Normal' -and -not (Test-Path -LiteralPath $cooldownPath -PathType Leaf))) {
            Write-Warning "Auto-prune aborted: cooldown entry is not a regular file: $cooldownPath"
            return
        }

        try {
            $lockStream = [System.IO.File]::Open(
                $lockPath,
                [System.IO.FileMode]::OpenOrCreate,
                [System.IO.FileAccess]::ReadWrite,
                [System.IO.FileShare]::ReadWrite
            )
            $lockStream.Lock(0, 1)
            $lockHeld = $true
        } catch [System.IO.IOException] {
            return
        } catch [System.UnauthorizedAccessException] {
            return
        }

        if (Test-PathChainHasReparsePoint -Path $pruneTempDir) {
            Write-Warning "Auto-prune aborted: reparse point appeared in temp chain: $pruneTempDir"
            return
        }

        $nowEpoch = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() / 1000.0
        if (Test-Path -LiteralPath $cooldownPath) {
            $cdState = Get-ReparsePointState -Path $cooldownPath
            if ($cdState -ne 'Normal' -or -not (Test-Path -LiteralPath $cooldownPath -PathType Leaf)) {
                Write-Warning "Auto-prune aborted: cooldown entry is not a regular file: $cooldownPath"
                return
            }
            $rawStamp = ([System.IO.File]::ReadAllText($cooldownPath, [System.Text.Encoding]::UTF8)).Trim()
            $lastRun = 0.0
            if (-not [double]::TryParse($rawStamp, [System.Globalization.NumberStyles]::Float, [System.Globalization.CultureInfo]::InvariantCulture, [ref]$lastRun)) {
                Write-Warning "Auto-prune found unreadable/non-numeric cooldown stamp: $cooldownPath"
                return
            }
            if (($nowEpoch - $lastRun) -lt $autoPruneCooldownSeconds) {
                return
            }
        }

        $pwsh = (Get-Command pwsh -ErrorAction SilentlyContinue)
        if (-not $pwsh) {
            Write-Warning 'Auto-prune skipped: pwsh not found on PATH.'
            return
        }

        if (-not (Write-CooldownStampAtomically -TempDir $pruneTempDir -CooldownPath $cooldownPath -EpochSeconds $nowEpoch)) {
            return
        }

        $psi = [System.Diagnostics.ProcessStartInfo]::new()
        $psi.FileName = $pwsh.Source
        $psi.UseShellExecute = $false
        $psi.RedirectStandardOutput = $true
        $psi.RedirectStandardError = $true
        $psi.CreateNoWindow = $true
        foreach ($arg in @(
            '-NoProfile',
            '-File',
            $pruneScript,
            '-BuildRoot',
            $fullRoot,
            '-MinFreeGiB',
            ([string]$RequiredGiB),
            '-MaxCacheGiB',
            '12',
            '-Quiet'
        )) {
            $null = $psi.ArgumentList.Add($arg)
        }

        $proc = [System.Diagnostics.Process]::new()
        $proc.StartInfo = $psi
        if (-not $proc.Start()) {
            Write-Warning 'Auto-prune failed: could not start pwsh process.'
            return
        }
        try {
            $stdoutTask = $proc.StandardOutput.ReadToEndAsync()
            $stderrTask = $proc.StandardError.ReadToEndAsync()
            $exited = $proc.WaitForExit($autoPruneTimeoutSeconds * 1000)
            if (-not $exited) {
                $killError = $null
                try { $proc.Kill($true) } catch { $killError = $_.Exception.Message }
                try { $null = $proc.WaitForExit(5000) } catch {}
                $hasExited = $false
                try { $hasExited = [bool]$proc.HasExited } catch {}
                if ($hasExited) {
                    Write-Warning "Auto-prune timed out after ${autoPruneTimeoutSeconds}s and was terminated."
                } else {
                    $detail = if ($killError) { " Kill error: $killError" } else { '' }
                    Write-Warning "Auto-prune timed out after ${autoPruneTimeoutSeconds}s; termination could not be confirmed (process may still be running).$detail"
                }
                return
            }
            $stderrText = ''
            try { $stderrText = $stderrTask.GetAwaiter().GetResult().Trim() } catch {}
            try { $null = $stdoutTask.GetAwaiter().GetResult() } catch {}
            if ($proc.ExitCode -ne 0) {
                Write-Warning "Auto-prune exited with code $($proc.ExitCode): $stderrText"
            }
        } finally {
            $proc.Dispose()
        }
    } catch {
        Write-Warning "Auto-prune skipped after error: $($_.Exception.Message)"
    } finally {
        if ($null -ne $lockStream) {
            if ($lockHeld) {
                try { $lockStream.Unlock(0, 1) } catch {}
            }
            try { $lockStream.Dispose() } catch {}
        }
    }
}

function Assert-BuildVolumeCapacity {
    param(
        [pscustomobject]$RootInfo,
        [double]$RequiredGiB
    )

    if ($RequiredGiB -lt 0) {
        throw '-MinimumFreeGiB cannot be negative.'
    }
    if ($RequiredGiB -eq 0) {
        return $null
    }
    $fullRoot = [System.IO.Path]::GetFullPath($RootInfo.Path)
    $volumeRoot = [System.IO.Path]::GetPathRoot($fullRoot)
    if ([string]::IsNullOrWhiteSpace($volumeRoot)) {
        throw "Cannot resolve the build volume for $fullRoot."
    }
    try {
        $drive = [System.IO.DriveInfo]::new($volumeRoot)
        $availableBytes = [int64]$drive.AvailableFreeSpace
    } catch {
        throw "Cannot read free space for build volume $volumeRoot`: $($_.Exception.Message)"
    }
    $requiredBytes = [int64][math]::Ceiling($RequiredGiB * 1GB)
    if ($availableBytes -lt $requiredBytes) {
        $availableGiB = [math]::Round($availableBytes / 1GB, 2)
        throw @"
NIOH3_BUILD_VOLUME_LOW_SPACE: $volumeRoot has $availableGiB GiB free; this run requires at least $RequiredGiB GiB.
Reuse the shared Cargo target or run `cargo clean --target-dir <explicit-disposable-target>` on a verified task-specific cache.
Do not delete source, deliverables, the shared target, or unrelated caches. Use -MinimumFreeGiB 0 only for a proven lightweight command.
"@
    }
    return $availableBytes
}

function Resolve-ProjectPython {
    param([string]$RequestedPython)

    $candidates = [System.Collections.Generic.List[string]]::new()
    if (-not [string]::IsNullOrWhiteSpace($RequestedPython)) {
        $candidates.Add($RequestedPython)
    } elseif (-not [string]::IsNullOrWhiteSpace($env:NIOH3_PYTHON)) {
        $candidates.Add($env:NIOH3_PYTHON)
    } else {
        $candidates.Add((Join-Path $projectRoot '.codex_tmp/v2-build-env/Scripts/python.exe'))
        $candidates.Add((Join-Path $projectRoot '.venv/Scripts/python.exe'))
    }

    foreach ($candidate in $candidates) {
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
            return (Resolve-Path -LiteralPath $candidate).Path
        }
    }

    throw @"
No prepared project Python environment was found.
Create .codex_tmp/v2-build-env and install tools/requirements.txt, or pass
-Python / NIOH3_PYTHON with an environment containing the tracked dependencies.
"@
}

# The build root, the shared Cargo cache and this run's isolated test temp are
# created before Python starts, so every child process (pytest, cargo, rustc,
# PyInstaller) inherits them. The per-run temp directory is unique, so parallel
# runs never share the temp tree Cargo and pytest lock; the Cargo target is
# deliberately shared and stays warm.
$rootInfo = Get-BuildRoot
$cargoTargetDirectory = Get-CargoTargetDirectory -RootInfo $rootInfo
$tempRoot = if ($rootInfo.Dedicated) {
    Join-Path $rootInfo.Path 'tmp'
} else {
    $rootInfo.Path
}
$freeBytes = if ($PrintEnvironment) {
    $null
} else {
    Invoke-BuildCacheAutoPrune -RootInfo $rootInfo -RequiredGiB $MinimumFreeGiB
    Assert-BuildVolumeCapacity -RootInfo $rootInfo -RequiredGiB $MinimumFreeGiB
}
$runTemp = Join-Path $tempRoot ('pytest-' + $PID + '-' + [guid]::NewGuid().ToString('N').Substring(0, 8))
# Cargo creates and tags its own target. It refuses to clean an untagged directory (#94).
foreach ($directory in @($rootInfo.Path, [System.IO.Path]::GetDirectoryName($cargoTargetDirectory), $tempRoot, $runTemp)) {
    New-Item -ItemType Directory -Path $directory -Force | Out-Null
}

$savedEnvironment = @{
    TEMP             = $env:TEMP
    TMP              = $env:TMP
    CARGO_TARGET_DIR = $env:CARGO_TARGET_DIR
}

$exitCode = 1
try {
    $env:TEMP = $runTemp
    $env:TMP = $runTemp
    $env:CARGO_TARGET_DIR = $cargoTargetDirectory

    if ($PrintEnvironment) {
        Write-Output ('NIOH3_ENV ROOT=' + $rootInfo.Path)
        Write-Output ('NIOH3_ENV CARGO_TARGET=' + $cargoTargetDirectory)
        Write-Output ('NIOH3_ENV TEMP_ROOT=' + $tempRoot)
        Write-Output ('NIOH3_ENV RUN_TEMP=' + $runTemp)
        $exitCode = 0
    } else {
        $pythonExecutable = Resolve-ProjectPython -RequestedPython $Python
        & $pythonExecutable -c 'import pytest'
        if ($LASTEXITCODE -ne 0) {
            throw "The selected Python environment is incomplete: $pythonExecutable. Install tools/requirements.txt."
        }

        if ([string]::IsNullOrWhiteSpace($LuaLibrary) -and
            [string]::IsNullOrWhiteSpace($env:LUA54_LIBRARY)) {
            $ceLuaLibrary = 'C:\Program Files\Cheat Engine\lua53-64.dll'
            if (Test-Path -LiteralPath $ceLuaLibrary -PathType Leaf) {
                $LuaLibrary = $ceLuaLibrary
            }
        }

        if (-not [string]::IsNullOrWhiteSpace($LuaLibrary)) {
            if (-not (Test-Path -LiteralPath $LuaLibrary -PathType Leaf)) {
                throw "The requested Lua shared library does not exist: $LuaLibrary"
            }
            $env:LUA54_LIBRARY = (Resolve-Path -LiteralPath $LuaLibrary).Path
        }

        Write-Host "Project Python: $pythonExecutable"
        Write-Host "Build root: $($rootInfo.Path)"
        Write-Host "Cargo target: $cargoTargetDirectory"
        Write-Host "Test temp: $runTemp"
        if ($null -ne $freeBytes) {
            Write-Host ('Build-volume free space: ' + [math]::Round($freeBytes / 1GB, 2) + ' GiB')
        }
        if (-not [string]::IsNullOrWhiteSpace($env:LUA54_LIBRARY)) {
            Write-Host "Lua test library: $env:LUA54_LIBRARY"
        }

        if (-not [string]::IsNullOrWhiteSpace($ScriptPath)) {
            $candidate = if ([System.IO.Path]::IsPathRooted($ScriptPath)) {
                $ScriptPath
            } else {
                Join-Path $projectRoot $ScriptPath
            }
            if (-not (Test-Path -LiteralPath $candidate -PathType Leaf)) {
                throw "The requested project Python script does not exist: $candidate"
            }
            $resolvedScript = (Resolve-Path -LiteralPath $candidate).Path
            & $pythonExecutable $resolvedScript @ScriptArgument
        } else {
            $pytestArguments = @('-m', 'pytest') + $PytestArgument + $TestPath
            & $pythonExecutable @pytestArguments
        }
        $exitCode = $LASTEXITCODE
    }
} finally {
    # The caller's environment is never left pointing at this run's directories.
    $env:TEMP = $savedEnvironment.TEMP
    $env:TMP = $savedEnvironment.TMP
    if ([string]::IsNullOrEmpty($savedEnvironment.CARGO_TARGET_DIR)) {
        Remove-Item -Path 'Env:CARGO_TARGET_DIR' -ErrorAction SilentlyContinue
    } else {
        $env:CARGO_TARGET_DIR = $savedEnvironment.CARGO_TARGET_DIR
    }
    # A failed run keeps this run's temp tree for inspection.
    if ($exitCode -eq 0 -and
        $runTemp.StartsWith($tempRoot, [System.StringComparison]::OrdinalIgnoreCase) -and
        (Test-Path -LiteralPath $runTemp -PathType Container)) {
        Remove-Item -LiteralPath $runTemp -Recurse -Force -ErrorAction SilentlyContinue
    }
}

exit $exitCode
