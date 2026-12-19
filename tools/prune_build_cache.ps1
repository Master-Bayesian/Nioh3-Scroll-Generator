[CmdletBinding(SupportsShouldProcess = $true)]
param(
    [string]$BuildRoot = $(if ($env:NIOH3_BUILD_ROOT) { $env:NIOH3_BUILD_ROOT } else { 'D:\Nioh3_v080_deliverables' }),
    [double]$MaxCacheGiB = 12.0,
    [double]$MinFreeGiB = 10.0,
    [int]$MaxAgeDays = 7,
    [int]$MinTempAgeHours = 24,
    [switch]$Aggressive,
    [switch]$Quiet,
    [switch]$Json
)

$ErrorActionPreference = 'Stop'

if ($MaxCacheGiB -lt 0) { throw '-MaxCacheGiB cannot be negative.' }
if ($MinFreeGiB -lt 0) { throw '-MinFreeGiB cannot be negative.' }
if ($MaxAgeDays -lt 0) { throw '-MaxAgeDays cannot be negative.' }
if ($MinTempAgeHours -lt 0) { throw '-MinTempAgeHours cannot be negative.' }

$isWindowsHost = if ($null -eq $IsWindows) { $env:OS -eq 'Windows_NT' } else { [bool]$IsWindows }
$pathComparison = if ($isWindowsHost) {
    [System.StringComparison]::OrdinalIgnoreCase
} else {
    [System.StringComparison]::Ordinal
}
$pathComparer = if ($isWindowsHost) {
    [System.StringComparer]::OrdinalIgnoreCase
} else {
    [System.StringComparer]::Ordinal
}

$nowUtc = [DateTime]::UtcNow
$tempCutoffUtc = $nowUtc.AddHours(-$MinTempAgeHours)
$ageCutoffUtc = $nowUtc.AddDays(-$MaxAgeDays)

$script:SkippedCount = 0
$script:ProtectedCount = 0
$script:ReclaimedTotalBytes = [int64]0
$script:StageResults = [System.Collections.Generic.List[object]]::new()

# Exact protected names inside tmp\ (always kept regardless of age or budget).
$protectedTempNames = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::OrdinalIgnoreCase)
$null = $protectedTempNames.Add('pc3-gpu-cuda-opt')

# Allowlisted leaked temp directory prefixes in <BuildRoot>\tmp\.
$leakedTempPrefixPattern = '^(nioh3-runtime-live-|nioh3-identity-|nioh3-data-t5a-|nioh3-dispatch-window-|nioh3-character-edit-|nioh3-policy-|nioh3-seed-group-|nioh3-packaging-|nioh3-favorites-|nioh3-backup-refresh-|nioh3-completion-|nioh3-runtime-candidate-|nioh-v2-locale-|nioh-log-|pc30001-favorites-|lint-controls-|accessory-category-limit-|manual-yasakani-add-|skill-slot-and-|dlc2-ui-|pc3-packaged-replay-|tlc-|pytest-)'

# Strictly match TLC state-check scratch directories in <BuildRoot>\tools\tla\.
$tlcCheckDirPattern = '^check-[0-9a-f]{32}$'

# Strictly match disposable isolated Cargo targets (or require explicit ownership marker).
$disposableTargetPattern = '^(?:protected-pc30001-\d+-\d+|[a-z0-9][a-z0-9._-]*-target-(?:disposable|isolated|scratch|tmp|test)(?:-[a-z0-9._-]+)?)$'
$disposableTargetMarkerName = '.nioh3-disposable-target'
$primaryTargetNames = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::OrdinalIgnoreCase)
$null = $primaryTargetNames.Add('tauri-target')
$null = $primaryTargetNames.Add('python-tests')

# Cargo deps artifact patterns (primary + sidecar sharing exact crate and 16-hex hash).
$depsPrimaryPattern = '^(?<crate>.+)-(?<hash>[0-9a-f]{16})\.(?<ext>rlib|rmeta|pdb|exe|dll|o)$'
$depsSidecarPattern = '^(?<crate>.+)-(?<hash>[0-9a-f]{16})\.(?<ext>d|exp|lib)$'

# Processes that may hold locks or execute binaries inside a Cargo target dir.
$activeCargoProcessNames = @('cargo', 'rustc', 'link')
$activeNiohProcessNames = @('nioh3-studio', 'nioh3-protected-worker', 'nioh3-readonly-worker')
$activeProcessNames = @($activeCargoProcessNames + $activeNiohProcessNames)

function Get-NormalizedFullPath {
    param([string]$Path)
    $full = [System.IO.Path]::GetFullPath($Path)
    $root = [System.IO.Path]::GetPathRoot($full)
    if ($full.Length -gt $root.Length) {
        return $full.TrimEnd([char[]]@('\', '/'))
    }
    return $full
}

function Test-PathStrictlyInside {
    param(
        [string]$CandidatePath,
        [string]$ParentPath
    )
    if ([string]::IsNullOrWhiteSpace($CandidatePath) -or [string]::IsNullOrWhiteSpace($ParentPath)) {
        return $false
    }
    $cand = Get-NormalizedFullPath -Path $CandidatePath
    $parent = Get-NormalizedFullPath -Path $ParentPath
    $prefix = if ($parent.EndsWith([System.IO.Path]::DirectorySeparatorChar)) {
        $parent
    } else {
        $parent + [System.IO.Path]::DirectorySeparatorChar
    }
    return $cand.StartsWith($prefix, $pathComparison)
}

function Get-ReparsePointStatus {
    param([string]$Path)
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

function Test-IsReparsePoint {
    param([string]$Path)
    return ((Get-ReparsePointStatus -Path $Path) -ne 'Normal')
}

function Test-PathChainHasReparsePoint {
    param([string]$Path)
    if ([string]::IsNullOrWhiteSpace($Path)) {
        return $true
    }
    try {
        $curr = Get-NormalizedFullPath -Path $Path
    } catch {
        return $true
    }
    while ($true) {
        $status = Get-ReparsePointStatus -Path $curr
        if ($status -ne 'Normal') {
            return $true
        }
        $parent = [System.IO.Path]::GetDirectoryName($curr)
        if ([string]::IsNullOrWhiteSpace($parent) -or [string]::Equals($parent, $curr, $pathComparison)) {
            return $false
        }
        $curr = $parent
    }
}

function Test-IsProtectedFilePath {
    param(
        [string]$FilePath,
        [string]$RootFull,
        [switch]$ProtectAnyExeUnderRelease
    )
    if ([string]::IsNullOrWhiteSpace($FilePath)) {
        return $true
    }
    $fileName = [System.IO.Path]::GetFileName($FilePath)
    if ($fileName.EndsWith('.patch', [System.StringComparison]::OrdinalIgnoreCase) -or
        $fileName.EndsWith('_RECEIPT.json', [System.StringComparison]::OrdinalIgnoreCase)) {
        return $true
    }
    if ($fileName.EndsWith('.exe', [System.StringComparison]::OrdinalIgnoreCase)) {
        $parentDir = [System.IO.Path]::GetDirectoryName($FilePath)
        if (-not [string]::IsNullOrWhiteSpace($parentDir)) {
            $parentName = [System.IO.Path]::GetFileName($parentDir)
            if ([string]::Equals($parentName, 'release', [System.StringComparison]::OrdinalIgnoreCase)) {
                return $true
            }
            if ($ProtectAnyExeUnderRelease) {
                $relPath = if (-not [string]::IsNullOrWhiteSpace($RootFull) -and (Test-PathStrictlyInside -CandidatePath $FilePath -ParentPath $RootFull)) {
                    $normRoot = Get-NormalizedFullPath -Path $RootFull
                    $normFile = Get-NormalizedFullPath -Path $FilePath
                    $normFile.Substring($normRoot.Length).TrimStart([char[]]@('\', '/'))
                } else {
                    $FilePath
                }
                $relDir = [System.IO.Path]::GetDirectoryName($relPath)
                if (-not [string]::IsNullOrWhiteSpace($relDir)) {
                    foreach ($segment in $relDir.Split([char[]]@('\', '/'), [System.StringSplitOptions]::RemoveEmptyEntries)) {
                        if ([string]::Equals($segment, 'release', [System.StringComparison]::OrdinalIgnoreCase)) {
                            return $true
                        }
                    }
                }
            }
        }
    }
    return $false
}

function Test-TreeProtected {
    param(
        [string]$DirPath,
        [Nullable[DateTime]]$CutoffUtc,
        [string]$RootFull,
        [switch]$CheckProtectedTempName,
        [switch]$AllowNestedReparse
    )
    if ($CheckProtectedTempName) {
        $name = [System.IO.Path]::GetFileName($DirPath)
        if ($protectedTempNames.Contains($name)) {
            return $true
        }
    }

    if (Test-PathChainHasReparsePoint -Path $DirPath) {
        return $true
    }

    try {
        $rootInfo = [System.IO.DirectoryInfo]::new($DirPath)
        if ($null -ne $CutoffUtc -and $rootInfo.LastWriteTimeUtc -ge $CutoffUtc) {
            return $true
        }
    } catch {
        return $true
    }

    # Fail-closed recursive inspection: IgnoreInaccessible = $false and no swallowed errors.
    $stack = [System.Collections.Generic.Stack[string]]::new()
    $stack.Push($DirPath)
    $enumOpts = [System.IO.EnumerationOptions]::new()
    $enumOpts.RecurseSubdirectories = $false
    $enumOpts.IgnoreInaccessible = $false
    $enumOpts.AttributesToSkip = [System.IO.FileAttributes]::None

    while ($stack.Count -gt 0) {
        $curr = $stack.Pop()
        $currStatus = Get-ReparsePointStatus -Path $curr
        if ($currStatus -eq 'Error') {
            return $true
        }
        if ($currStatus -eq 'ReparsePoint') {
            if ($AllowNestedReparse -and -not [string]::Equals($curr, $DirPath, $pathComparison)) {
                continue
            }
            return $true
        }

        try {
            $files = [System.IO.Directory]::EnumerateFiles($curr, '*', $enumOpts)
            foreach ($file in $files) {
                $fileStatus = Get-ReparsePointStatus -Path $file
                if ($fileStatus -eq 'Error') {
                    return $true
                }
                if ($fileStatus -eq 'ReparsePoint') {
                    if ($AllowNestedReparse) {
                        continue
                    }
                    return $true
                }
                if (Test-IsProtectedFilePath -FilePath $file -RootFull $RootFull -ProtectAnyExeUnderRelease) {
                    return $true
                }
                if ($null -ne $CutoffUtc) {
                    $fi = [System.IO.FileInfo]::new($file)
                    if ($fi.LastWriteTimeUtc -ge $CutoffUtc) {
                        return $true
                    }
                }
            }

            $subs = [System.IO.Directory]::EnumerateDirectories($curr, '*', $enumOpts)
            foreach ($sub in $subs) {
                $subStatus = Get-ReparsePointStatus -Path $sub
                if ($subStatus -eq 'Error') {
                    return $true
                }
                if ($subStatus -eq 'ReparsePoint') {
                    if ($AllowNestedReparse) {
                        continue
                    }
                    return $true
                }
                if ($null -ne $CutoffUtc) {
                    $si = [System.IO.DirectoryInfo]::new($sub)
                    if ($si.LastWriteTimeUtc -ge $CutoffUtc) {
                        return $true
                    }
                }
                $stack.Push($sub)
            }
        } catch {
            # Fail closed on any IO, UnauthorizedAccess, or enumeration error.
            return $true
        }
    }

    return $false
}

function Get-DirectorySizeNoReparse {
    param([string]$Path)
    $total = [int64]0
    if (-not (Test-Path -LiteralPath $Path -PathType Container)) {
        return $total
    }
    if (Test-PathChainHasReparsePoint -Path $Path) {
        return $total
    }
    $stack = [System.Collections.Generic.Stack[string]]::new()
    $stack.Push($Path)
    $enumOpts = [System.IO.EnumerationOptions]::new()
    $enumOpts.RecurseSubdirectories = $false
    $enumOpts.IgnoreInaccessible = $true
    $enumOpts.AttributesToSkip = [System.IO.FileAttributes]::ReparsePoint
    while ($stack.Count -gt 0) {
        $dir = $stack.Pop()
        if ((Get-ReparsePointStatus -Path $dir) -ne 'Normal') {
            continue
        }
        try {
            foreach ($file in [System.IO.Directory]::EnumerateFiles($dir, '*', $enumOpts)) {
                if ((Get-ReparsePointStatus -Path $file) -ne 'Normal') {
                    continue
                }
                try {
                    $fi = [System.IO.FileInfo]::new($file)
                    $total += $fi.Length
                } catch {}
            }
            foreach ($sub in [System.IO.Directory]::EnumerateDirectories($dir, '*', $enumOpts)) {
                if ((Get-ReparsePointStatus -Path $sub) -eq 'Normal') {
                    $stack.Push($sub)
                }
            }
        } catch {}
    }
    return $total
}

function Get-TrackedCacheBytes {
    param([string]$RootFull)
    $total = [int64]0
    $buildCacheDir = Join-Path $RootFull 'build-cache'
    if (Test-Path -LiteralPath $buildCacheDir -PathType Container) {
        if (Test-PathChainHasReparsePoint -Path $buildCacheDir) {
            Write-Warning "Skipping reparse-point build-cache directory during size accounting: $buildCacheDir"
            $script:SkippedCount++
        } else {
            $total += Get-DirectorySizeNoReparse -Path $buildCacheDir
        }
    }
    $tmpDir = Join-Path $RootFull 'tmp'
    if (Test-Path -LiteralPath $tmpDir -PathType Container) {
        if (Test-PathChainHasReparsePoint -Path $tmpDir) {
            Write-Warning "Skipping reparse-point tmp directory during size accounting: $tmpDir"
            $script:SkippedCount++
        } else {
            $total += Get-DirectorySizeNoReparse -Path $tmpDir
        }
    }
    $toolsDir = Join-Path $RootFull 'tools'
    $tlaDir = Join-Path $toolsDir 'tla'
    if (Test-Path -LiteralPath $toolsDir -PathType Container) {
        if (Test-PathChainHasReparsePoint -Path $toolsDir) {
            Write-Warning "Skipping reparse-point tools directory during size accounting: $toolsDir"
            $script:SkippedCount++
        } elseif (Test-Path -LiteralPath $tlaDir -PathType Container) {
            if (Test-PathChainHasReparsePoint -Path $tlaDir) {
                Write-Warning "Skipping reparse-point tools\tla directory during size accounting: $tlaDir"
                $script:SkippedCount++
            } else {
                try {
                    foreach ($entry in [System.IO.Directory]::EnumerateDirectories($tlaDir)) {
                        $name = [System.IO.Path]::GetFileName($entry)
                        if ($name -match $tlcCheckDirPattern) {
                            if ((Get-ReparsePointStatus -Path $entry) -ne 'Normal') {
                                $script:SkippedCount++
                            } else {
                                $total += Get-DirectorySizeNoReparse -Path $entry
                            }
                        }
                    }
                } catch {
                    Write-Warning "Cannot enumerate tools\tla during size accounting: $($_.Exception.Message)"
                    $script:SkippedCount++
                }
            }
        }
    }
    return $total
}

function Get-VolumeFreeBytes {
    param([string]$RootFull)
    try {
        $volumeRoot = [System.IO.Path]::GetPathRoot($RootFull)
        if ([string]::IsNullOrWhiteSpace($volumeRoot)) { return [int64]0 }
        $drive = [System.IO.DriveInfo]::new($volumeRoot)
        return [int64]$drive.AvailableFreeSpace
    } catch {
        Write-Warning "Cannot read free space for ${RootFull}: $($_.Exception.Message)"
        return [int64]0
    }
}

function Get-ActiveProcessStatus {
    $records = [System.Collections.Generic.List[object]]::new()
    $uncertain = $false
    $reason = ''

    try {
        $procs = @(Get-Process -Name $activeProcessNames -ErrorAction SilentlyContinue)
    } catch {
        return [pscustomobject]@{
            Processes = $records
            Uncertain = $true
            Reason    = "Unable to enumerate active processes: $($_.Exception.Message)"
        }
    }

    if ($procs.Count -eq 0) {
        return [pscustomobject]@{
            Processes = $records
            Uncertain = $false
            Reason    = ''
        }
    }

    if (-not $isWindowsHost) {
        return [pscustomobject]@{
            Processes = $records
            Uncertain = $true
            Reason    = 'Active Cargo/Rust/linker/Nioh3 process detected on non-Windows host; target ownership uncertain.'
        }
    }

    $wmiByPid = @{}
    try {
        $filter = ($procs | ForEach-Object { "ProcessId=$($_.Id)" }) -join ' OR '
        $wmiProcs = @(Get-CimInstance -ClassName Win32_Process -Filter $filter -ErrorAction Stop)
        foreach ($wp in $wmiProcs) {
            $wmiByPid[[int]$wp.ProcessId] = $wp
        }
    } catch {
        return [pscustomobject]@{
            Processes = $records
            Uncertain = $true
            Reason    = "Unable to read Win32_Process metadata for active processes: $($_.Exception.Message)"
        }
    }

    foreach ($proc in $procs) {
        $procId = [int]$proc.Id
        $name = [string]$proc.ProcessName
        if (-not $wmiByPid.ContainsKey($procId)) {
            $uncertain = $true
            $reason = "Missing Win32_Process metadata for $name (pid=$procId)."
            continue
        }
        $wp = $wmiByPid[$procId]
        $exePath = [string]$wp.ExecutablePath
        $cmdLine = [string]$wp.CommandLine
        $isCargoFamily = $activeCargoProcessNames -contains $name.ToLowerInvariant()

        if ($isCargoFamily) {
            if ([string]::IsNullOrWhiteSpace($cmdLine)) {
                $uncertain = $true
                $reason = "Unreadable command line for active $name (pid=$procId)."
            }
        } else {
            if ([string]::IsNullOrWhiteSpace($exePath) -and [string]::IsNullOrWhiteSpace($cmdLine)) {
                $uncertain = $true
                $reason = "Unreadable executable/command line for active $name (pid=$procId)."
            }
        }

        $records.Add([pscustomobject]@{
            ProcessId      = $procId
            Name           = $name
            IsCargoFamily  = $isCargoFamily
            ExecutablePath = $exePath
            CommandLine    = $cmdLine
        })
    }

    return [pscustomobject]@{
        Processes = $records
        Uncertain = $uncertain
        Reason    = $reason
    }
}

function Test-ProcessBlocksTarget {
    param(
        [pscustomobject]$ProcessStatus,
        [string]$TargetDir
    )
    if ($ProcessStatus.Uncertain) {
        return [pscustomobject]@{ Blocked = $true; Reason = $ProcessStatus.Reason }
    }
    $targetNorm = Get-NormalizedFullPath -Path $TargetDir
    $targetSlash = $targetNorm.Replace('\', '/')

    foreach ($p in $ProcessStatus.Processes) {
        $exe = [string]$p.ExecutablePath
        $cmd = [string]$p.CommandLine
        if ((-not [string]::IsNullOrWhiteSpace($exe)) -and
            ($exe.IndexOf($targetNorm, $pathComparison) -ge 0 -or $exe.IndexOf($targetSlash, $pathComparison) -ge 0)) {
            return [pscustomobject]@{ Blocked = $true; Reason = "Active $($p.Name) (pid=$($p.ProcessId)) executable matches target." }
        }
        if ((-not [string]::IsNullOrWhiteSpace($cmd)) -and
            ($cmd.IndexOf($targetNorm, $pathComparison) -ge 0 -or $cmd.IndexOf($targetSlash, $pathComparison) -ge 0)) {
            return [pscustomobject]@{ Blocked = $true; Reason = "Active $($p.Name) (pid=$($p.ProcessId)) command line references target." }
        }
        if ($p.IsCargoFamily) {
            $procNameLower = $p.Name.ToLowerInvariant()
            if ($procNameLower -eq 'cargo') {
                # Cargo may inherit CARGO_TARGET_DIR from environment without passing --target-dir.
                if ($cmd -notmatch '--target-dir(?:=|\s+)') {
                    return [pscustomobject]@{ Blocked = $true; Reason = "Active cargo (pid=$($p.ProcessId)) has no explicit --target-dir; ownership uncertain." }
                }
            } elseif ($procNameLower -eq 'rustc') {
                if ($cmd -notmatch '--out-dir(?:=|\s+)') {
                    return [pscustomobject]@{ Blocked = $true; Reason = "Active rustc (pid=$($p.ProcessId)) has no explicit --out-dir; ownership uncertain." }
                }
            } elseif ($procNameLower -eq 'link') {
                if ($cmd -notmatch '(?i)/OUT:') {
                    return [pscustomobject]@{ Blocked = $true; Reason = "Active link (pid=$($p.ProcessId)) has no explicit /OUT:; ownership uncertain." }
                }
            }
        }
    }

    return [pscustomobject]@{ Blocked = $false; Reason = '' }
}

function Get-CargoTargetLockPaths {
    param([string]$TargetDir)
    $targetNorm = Get-NormalizedFullPath -Path $TargetDir
    return @(
        (Join-Path $targetNorm '.cargo-lock'),
        (Join-Path $targetNorm '.cargo-build-lock'),
        (Join-Path (Join-Path $targetNorm 'debug') '.cargo-lock'),
        (Join-Path (Join-Path $targetNorm 'debug') '.cargo-build-lock'),
        (Join-Path (Join-Path $targetNorm 'release') '.cargo-lock'),
        (Join-Path (Join-Path $targetNorm 'release') '.cargo-build-lock')
    )
}

function Enter-CargoTargetLock {
    param(
        [string]$TargetDir,
        [string]$RootFull,
        [switch]$CreatePrimaryLock,
        [bool]$IsWhatIf
    )
    $targetNorm = Get-NormalizedFullPath -Path $TargetDir
    if (-not (Test-PathStrictlyInside -CandidatePath $targetNorm -ParentPath $RootFull)) {
        return $null
    }
    if (Test-PathChainHasReparsePoint -Path $targetNorm) {
        return $null
    }
    foreach ($profile in @('debug', 'release')) {
        $profileDir = Join-Path $targetNorm $profile
        if ((Test-Path -LiteralPath $profileDir -PathType Container) -and (Test-PathChainHasReparsePoint -Path $profileDir)) {
            return $null
        }
    }

    $streams = [System.Collections.Generic.List[System.IO.FileStream]]::new()
    $lockPaths = [System.Collections.Generic.HashSet[string]]::new($pathComparer)
    $primaryLock = Join-Path $targetNorm '.cargo-lock'

    try {
        foreach ($lockFile in (Get-CargoTargetLockPaths -TargetDir $targetNorm)) {
            $exists = Test-Path -LiteralPath $lockFile -PathType Leaf
            if (-not $exists) {
                if ($CreatePrimaryLock -and -not $IsWhatIf -and [string]::Equals($lockFile, $primaryLock, $pathComparison)) {
                    if (Test-PathChainHasReparsePoint -Path $targetNorm) {
                        throw "Reparse point detected in target chain: $targetNorm"
                    }
                    $stream = [System.IO.File]::Open(
                        $lockFile,
                        [System.IO.FileMode]::OpenOrCreate,
                        [System.IO.FileAccess]::ReadWrite,
                        [System.IO.FileShare]::None
                    )
                    $streams.Add($stream)
                    $null = $lockPaths.Add((Get-NormalizedFullPath -Path $lockFile))
                }
                continue
            }
            if (Test-PathChainHasReparsePoint -Path $lockFile) {
                throw "Lock file path chain contains a reparse point: $lockFile"
            }
            $stream = [System.IO.File]::Open(
                $lockFile,
                [System.IO.FileMode]::Open,
                [System.IO.FileAccess]::ReadWrite,
                [System.IO.FileShare]::None
            )
            $streams.Add($stream)
            $null = $lockPaths.Add((Get-NormalizedFullPath -Path $lockFile))
        }
    } catch {
        foreach ($s in $streams) {
            try { $s.Dispose() } catch {}
        }
        return $null
    }

    return [pscustomobject]@{
        TargetDir = $targetNorm
        Streams   = $streams
        LockPaths = $lockPaths
    }
}

function Exit-CargoTargetLock {
    param([pscustomobject]$LockContext)
    if ($null -eq $LockContext) {
        return
    }
    foreach ($s in $LockContext.Streams) {
        if ($null -ne $s) {
            try { $s.Dispose() } catch {}
        }
    }
}

function Test-IsDisposableTargetCandidate {
    param([string]$DirPath)
    $name = [System.IO.Path]::GetFileName($DirPath)
    if ($primaryTargetNames.Contains($name)) {
        return $false
    }
    if ($name -match $disposableTargetPattern) {
        return $true
    }
    $markerPath = Join-Path $DirPath $disposableTargetMarkerName
    if ((Test-Path -LiteralPath $markerPath -PathType Leaf) -and
        ((Get-ReparsePointStatus -Path $markerPath) -eq 'Normal')) {
        return $true
    }
    return $false
}

function Remove-FileSafely {
    param(
        [string]$FilePath,
        [string]$AllowedSubroot,
        [string]$ActionLabel,
        [string]$RootFull,
        [System.Collections.Generic.HashSet[string]]$PreservePaths = $null,
        [switch]$ProtectAnyExeUnderRelease
    )
    if (-not (Test-PathStrictlyInside -CandidatePath $FilePath -ParentPath $AllowedSubroot) -or
        -not (Test-PathStrictlyInside -CandidatePath $FilePath -ParentPath $RootFull)) {
        $script:ProtectedCount++
        return [int64]0
    }
    $normFile = Get-NormalizedFullPath -Path $FilePath
    if ($null -ne $PreservePaths -and $PreservePaths.Contains($normFile)) {
        return [int64]0
    }
    if (-not (Test-Path -LiteralPath $normFile -PathType Leaf)) {
        return [int64]0
    }
    # Revalidate the ENTIRE ancestor chain from drive root down to the leaf right before deletion.
    if (Test-PathChainHasReparsePoint -Path $normFile) {
        Write-Warning "Skipping file with reparse point in path chain: $normFile"
        $script:SkippedCount++
        return [int64]0
    }
    if (Test-IsProtectedFilePath -FilePath $normFile -RootFull $RootFull -ProtectAnyExeUnderRelease:$ProtectAnyExeUnderRelease) {
        $script:ProtectedCount++
        return [int64]0
    }

    $size = [int64]0
    try {
        $fi = [System.IO.FileInfo]::new($normFile)
        $size = $fi.Length
    } catch {
        $script:SkippedCount++
        return [int64]0
    }

    if (-not $PSCmdlet.ShouldProcess($normFile, $ActionLabel)) {
        if ($WhatIfPreference) {
            return $size
        }
        $script:SkippedCount++
        return [int64]0
    }

    # Final chain check immediately prior to unlink.
    if (Test-PathChainHasReparsePoint -Path $normFile) {
        Write-Warning "Skipping file after path-chain changed before delete: $normFile"
        $script:SkippedCount++
        return [int64]0
    }

    try {
        [System.IO.File]::Delete($normFile)
        return $size
    } catch [System.UnauthorizedAccessException] {
        try {
            $attr = [System.IO.File]::GetAttributes($normFile)
            if (($attr -band [System.IO.FileAttributes]::ReadOnly) -ne 0 -and
                ($attr -band [System.IO.FileAttributes]::ReparsePoint) -eq 0 -and
                -not (Test-PathChainHasReparsePoint -Path $normFile)) {
                [System.IO.File]::SetAttributes($normFile, ($attr -band (-bnot [System.IO.FileAttributes]::ReadOnly)))
                [System.IO.File]::Delete($normFile)
                return $size
            }
        } catch {}
        Write-Warning "Skipping locked/unwritable file: $normFile ($($_.Exception.Message))"
        $script:SkippedCount++
        return [int64]0
    } catch {
        Write-Warning "Skipping file: $normFile ($($_.Exception.Message))"
        $script:SkippedCount++
        return [int64]0
    }
}

function Remove-DirectorySafely {
    param(
        [string]$DirPath,
        [string]$AllowedSubroot,
        [string]$ActionLabel,
        [string]$RootFull,
        [System.Collections.Generic.HashSet[string]]$PreservePaths = $null
    )
    if (-not (Test-PathStrictlyInside -CandidatePath $DirPath -ParentPath $AllowedSubroot) -or
        -not (Test-PathStrictlyInside -CandidatePath $DirPath -ParentPath $RootFull)) {
        $script:ProtectedCount++
        return [int64]0
    }
    $normDir = Get-NormalizedFullPath -Path $DirPath
    if (-not (Test-Path -LiteralPath $normDir -PathType Container)) {
        return [int64]0
    }
    if (Test-PathChainHasReparsePoint -Path $normDir) {
        Write-Warning "Skipping directory with reparse point in path chain: $normDir"
        $script:SkippedCount++
        return [int64]0
    }

    if (-not $PSCmdlet.ShouldProcess($normDir, $ActionLabel)) {
        if ($WhatIfPreference) {
            return (Get-DirectorySizeNoReparse -Path $normDir)
        }
        $script:SkippedCount++
        return [int64]0
    }

    # Walk bottom-up explicitly without following or deleting reparse points.
    $reclaimed = [int64]0
    $stack = [System.Collections.Generic.Stack[object]]::new()
    $stack.Push([pscustomobject]@{ Path = $normDir; Expanded = $false })
    $enumOpts = [System.IO.EnumerationOptions]::new()
    $enumOpts.RecurseSubdirectories = $false
    $enumOpts.IgnoreInaccessible = $false
    $enumOpts.AttributesToSkip = [System.IO.FileAttributes]::None

    while ($stack.Count -gt 0) {
        $item = $stack.Pop()
        $curr = $item.Path
        if (Test-PathChainHasReparsePoint -Path $curr) {
            Write-Warning "Skipping directory with reparse point in path chain: $curr"
            $script:SkippedCount++
            continue
        }
        if (-not $item.Expanded) {
            $stack.Push([pscustomobject]@{ Path = $curr; Expanded = $true })
            try {
                foreach ($sub in [System.IO.Directory]::EnumerateDirectories($curr, '*', $enumOpts)) {
                    $subStatus = Get-ReparsePointStatus -Path $sub
                    if ($subStatus -ne 'Normal') {
                        Write-Warning "Skipping nested reparse point or unreadable directory: $sub"
                        $script:SkippedCount++
                    } else {
                        $stack.Push([pscustomobject]@{ Path = $sub; Expanded = $false })
                    }
                }
            } catch {
                Write-Warning "Cannot enumerate directory: $curr ($($_.Exception.Message))"
                $script:SkippedCount++
            }
            continue
        }

        try {
            foreach ($file in [System.IO.Directory]::EnumerateFiles($curr, '*', $enumOpts)) {
                $normFile = Get-NormalizedFullPath -Path $file
                if ($null -ne $PreservePaths -and $PreservePaths.Contains($normFile)) {
                    continue
                }
                if (Test-PathChainHasReparsePoint -Path $normFile) {
                    Write-Warning "Skipping nested reparse point or redirected file: $normFile"
                    $script:SkippedCount++
                    continue
                }
                if (Test-IsProtectedFilePath -FilePath $normFile -RootFull $RootFull -ProtectAnyExeUnderRelease) {
                    $script:ProtectedCount++
                    continue
                }
                $size = [int64]0
                try {
                    $size = ([System.IO.FileInfo]::new($normFile)).Length
                } catch {
                    $script:SkippedCount++
                    continue
                }
                try {
                    [System.IO.File]::Delete($normFile)
                    $reclaimed += $size
                } catch [System.UnauthorizedAccessException] {
                    $deleted = $false
                    try {
                        $attr = [System.IO.File]::GetAttributes($normFile)
                        if (($attr -band [System.IO.FileAttributes]::ReadOnly) -ne 0 -and
                            ($attr -band [System.IO.FileAttributes]::ReparsePoint) -eq 0 -and
                            -not (Test-PathChainHasReparsePoint -Path $normFile)) {
                            [System.IO.File]::SetAttributes($normFile, ($attr -band (-bnot [System.IO.FileAttributes]::ReadOnly)))
                            [System.IO.File]::Delete($normFile)
                            $reclaimed += $size
                            $deleted = $true
                        }
                    } catch {}
                    if (-not $deleted) {
                        Write-Warning "Skipping locked/unwritable file: $normFile"
                        $script:SkippedCount++
                    }
                } catch {
                    Write-Warning "Skipping file: $normFile ($($_.Exception.Message))"
                    $script:SkippedCount++
                }
            }
        } catch {
            Write-Warning "Cannot enumerate files in: $curr ($($_.Exception.Message))"
            $script:SkippedCount++
            continue
        }

        try {
            if (Test-PathChainHasReparsePoint -Path $curr) {
                $script:SkippedCount++
                continue
            }
            $remaining = [System.Linq.Enumerable]::Any([System.IO.Directory]::EnumerateFileSystemEntries($curr))
            if (-not $remaining) {
                [System.IO.Directory]::Delete($curr, $false)
            }
        } catch {
            Write-Warning "Skipping non-empty or locked directory: $curr ($($_.Exception.Message))"
            $script:SkippedCount++
        }
    }

    return $reclaimed
}

function Get-DepsHashSets {
    param(
        [string]$DepsDir,
        [string]$RootFull,
        [DateTime]$CutoffUtc,
        [Nullable[DateTime]]$AgeCutoffUtc = $null
    )
    if (Test-PathChainHasReparsePoint -Path $DepsDir) {
        return $null
    }

    $setsByKey = [System.Collections.Generic.Dictionary[string, object]]::new($pathComparer)
    $enumOpts = [System.IO.EnumerationOptions]::new()
    $enumOpts.RecurseSubdirectories = $false
    $enumOpts.IgnoreInaccessible = $false
    $enumOpts.AttributesToSkip = [System.IO.FileAttributes]::None

    try {
        foreach ($file in [System.IO.Directory]::EnumerateFiles($DepsDir, '*', $enumOpts)) {
            $name = [System.IO.Path]::GetFileName($file)
            $isPrimary = $false
            $isSidecar = $false
            if ($name -match $depsPrimaryPattern) {
                $isPrimary = $true
            } elseif ($name -match $depsSidecarPattern) {
                $isSidecar = $true
            } else {
                continue
            }

            $crate = $Matches['crate']
            $hash = $Matches['hash']
            $key = "$crate|$hash"

            if (-not $setsByKey.ContainsKey($key)) {
                $setsByKey[$key] = [pscustomobject]@{
                    Key             = $key
                    Crate           = $crate
                    Hash            = $hash
                    Primaries       = [System.Collections.Generic.List[object]]::new()
                    Sidecars        = [System.Collections.Generic.List[object]]::new()
                    MaxLastWrite    = [DateTime]::MinValue
                    AnyRecent       = $false
                    AllOlderThanAge = $true
                    HasProtected    = $false
                    Unsafe          = $false
                }
            }
            $setObj = $setsByKey[$key]

            $fileStatus = Get-ReparsePointStatus -Path $file
            if ($fileStatus -ne 'Normal') {
                $setObj.Unsafe = $true
                continue
            }

            if (Test-IsProtectedFilePath -FilePath $file -RootFull $RootFull) {
                $setObj.HasProtected = $true
            }

            try {
                $fi = [System.IO.FileInfo]::new($file)
                $lw = $fi.LastWriteTimeUtc
            } catch {
                $setObj.Unsafe = $true
                continue
            }

            if ($lw -gt $setObj.MaxLastWrite) {
                $setObj.MaxLastWrite = $lw
            }
            if ($lw -ge $CutoffUtc) {
                $setObj.AnyRecent = $true
            }
            if ($null -ne $AgeCutoffUtc -and $lw -ge $AgeCutoffUtc) {
                $setObj.AllOlderThanAge = $false
            }

            $entry = [pscustomobject]@{
                Path      = $file
                Name      = $name
                LastWrite = $lw
            }
            if ($isPrimary) {
                $setObj.Primaries.Add($entry)
            } elseif ($isSidecar) {
                $setObj.Sidecars.Add($entry)
            }
        }
    } catch {
        Write-Warning "Cannot safely enumerate deps directory: $DepsDir ($($_.Exception.Message))"
        return $null
    }

    return $setsByKey
}

function Remove-DepsHashSetAtomically {
    param(
        [pscustomobject]$HashSet,
        [string]$DepsDir,
        [string]$RootFull,
        [DateTime]$CutoffUtc,
        [Nullable[DateTime]]$AgeCutoffUtc,
        [string]$PrimaryLabel,
        [string]$SidecarLabel,
        [System.Collections.Generic.HashSet[string]]$PreservePaths = $null
    )
    if ($HashSet.Unsafe -or $HashSet.HasProtected -or $HashSet.AnyRecent) {
        $script:ProtectedCount++
        return [pscustomobject]@{ Bytes = [int64]0; Evicted = $false }
    }
    if (Test-PathChainHasReparsePoint -Path $DepsDir) {
        $script:SkippedCount++
        return [pscustomobject]@{ Bytes = [int64]0; Evicted = $false }
    }

    # Revalidate every file in the hash-set under lock before deleting anything.
    $allFiles = @($HashSet.Primaries) + @($HashSet.Sidecars)
    foreach ($entry in $allFiles) {
        if (-not (Test-Path -LiteralPath $entry.Path -PathType Leaf)) {
            continue
        }
        if (Test-PathChainHasReparsePoint -Path $entry.Path) {
            $script:SkippedCount++
            return [pscustomobject]@{ Bytes = [int64]0; Evicted = $false }
        }
        if (Test-IsProtectedFilePath -FilePath $entry.Path -RootFull $RootFull) {
            $script:ProtectedCount++
            return [pscustomobject]@{ Bytes = [int64]0; Evicted = $false }
        }
        try {
            $fi = [System.IO.FileInfo]::new($entry.Path)
            if ($fi.LastWriteTimeUtc -ge $CutoffUtc) {
                $script:ProtectedCount++
                return [pscustomobject]@{ Bytes = [int64]0; Evicted = $false }
            }
            if ($null -ne $AgeCutoffUtc -and $fi.LastWriteTimeUtc -ge $AgeCutoffUtc) {
                $script:ProtectedCount++
                return [pscustomobject]@{ Bytes = [int64]0; Evicted = $false }
            }
        } catch {
            $script:SkippedCount++
            return [pscustomobject]@{ Bytes = [int64]0; Evicted = $false }
        }
    }

    # Delete primaries first. Only delete matching sidecars if ALL primaries are gone.
    $reclaimed = [int64]0
    $allPrimariesRemoved = $true
    foreach ($p in $HashSet.Primaries) {
        $b = Remove-FileSafely -FilePath $p.Path -AllowedSubroot $DepsDir -ActionLabel $PrimaryLabel -RootFull $RootFull -PreservePaths $PreservePaths
        $reclaimed += $b
        if (-not $WhatIfPreference -and (Test-Path -LiteralPath $p.Path -PathType Leaf)) {
            $allPrimariesRemoved = $false
        }
    }

    if (-not $allPrimariesRemoved) {
        Write-Warning "Primary removal incomplete for $($HashSet.Crate)-$($HashSet.Hash); preserving matching sidecars."
        $script:SkippedCount++
        return [pscustomobject]@{ Bytes = $reclaimed; Evicted = $false }
    }

    foreach ($s in $HashSet.Sidecars) {
        $b = Remove-FileSafely -FilePath $s.Path -AllowedSubroot $DepsDir -ActionLabel $SidecarLabel -RootFull $RootFull -PreservePaths $PreservePaths
        $reclaimed += $b
    }

    return [pscustomobject]@{ Bytes = $reclaimed; Evicted = $true }
}

function Get-CurrentBudgetState {
    param(
        [string]$RootFull,
        [int64]$BeforeCacheBytes,
        [int64]$BeforeFreeBytes,
        [int64]$ReclaimedBytes,
        [bool]$IsWhatIf
    )
    $estCache = [math]::Max([int64]0, $BeforeCacheBytes - $ReclaimedBytes)
    $estFree = if ($IsWhatIf) {
        $BeforeFreeBytes + $ReclaimedBytes
    } else {
        Get-VolumeFreeBytes -RootFull $RootFull
    }
    return [pscustomobject]@{
        CacheBytes = $estCache
        FreeBytes  = $estFree
    }
}

function Test-WithinBudget {
    param(
        [pscustomobject]$State,
        [int64]$MaxCacheBytes,
        [int64]$MinFreeBytes
    )
    return ($State.CacheBytes -le $MaxCacheBytes) -and ($State.FreeBytes -ge $MinFreeBytes)
}

function Add-StageResult {
    param(
        [string]$StageName,
        [int64]$BytesReclaimed,
        [int]$ItemsRemoved,
        [bool]$SkippedBecauseWithinBudget = $false
    )
    $script:StageResults.Add([pscustomobject]@{
        stage                      = $StageName
        reclaimedBytes             = $BytesReclaimed
        reclaimedMiB               = [math]::Round($BytesReclaimed / 1MB, 2)
        itemsRemoved               = $ItemsRemoved
        skippedBecauseWithinBudget = $SkippedBecauseWithinBudget
    })
}

# --- Main ---

if (-not (Test-Path -LiteralPath $BuildRoot -PathType Container)) {
    $emptySummary = [pscustomobject]@{
        buildRoot       = $BuildRoot
        whatIf          = [bool]$WhatIfPreference
        aggressive      = [bool]$Aggressive
        maxCacheGiB     = $MaxCacheGiB
        minFreeGiB      = $MinFreeGiB
        maxAgeDays      = $MaxAgeDays
        minTempAgeHours = $MinTempAgeHours
        beforeFreeGiB   = 0
        afterFreeGiB    = 0
        beforeCacheGiB  = 0
        afterCacheGiB   = 0
        reclaimedBytes  = 0
        reclaimedGiB    = 0
        skippedCount    = 0
        protectedCount  = 0
        stages          = @()
    }
    if ($Json) {
        Write-Output ($emptySummary | ConvertTo-Json -Depth 5)
    } elseif (-not $Quiet) {
        Write-Host "Build root does not exist: $BuildRoot (nothing to prune)."
    }
    exit 0
}

$buildRootFull = Get-NormalizedFullPath -Path $BuildRoot
if (Test-PathChainHasReparsePoint -Path $buildRootFull) {
    throw "Refusing to prune a BuildRoot with a reparse point or unreadable ancestor in its path chain: $buildRootFull"
}

$maxCacheBytes = [int64][math]::Floor($MaxCacheGiB * 1GB)
$minFreeBytes = [int64][math]::Ceiling($MinFreeGiB * 1GB)

$tmpRoot = Join-Path $buildRootFull 'tmp'
$buildCacheRoot = Join-Path $buildRootFull 'build-cache'
$rustTempRoot = Join-Path $buildCacheRoot 'rust-temp'
$toolsRoot = Join-Path $buildRootFull 'tools'
$tlaRoot = Join-Path $toolsRoot 'tla'

$beforeFreeBytes = Get-VolumeFreeBytes -RootFull $buildRootFull
$beforeCacheBytes = Get-TrackedCacheBytes -RootFull $buildRootFull

$stoppedEarly = $false

# Stage 1: Leaked temp trees in tmp\ and build-cache\rust-temp\
$state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
if (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes) {
    $stoppedEarly = $true
    Add-StageResult -StageName 'stage1_leaked_temp' -BytesReclaimed 0 -ItemsRemoved 0 -SkippedBecauseWithinBudget $true
} else {
    $stageBytes = [int64]0
    $stageItems = 0
    $candidates = [System.Collections.Generic.List[object]]::new()

    if ((Test-Path -LiteralPath $tmpRoot -PathType Container) -and -not (Test-PathChainHasReparsePoint -Path $tmpRoot)) {
        try {
            foreach ($dir in [System.IO.Directory]::EnumerateDirectories($tmpRoot)) {
                $name = [System.IO.Path]::GetFileName($dir)
                if ($name -notmatch $leakedTempPrefixPattern) {
                    continue
                }
                if ((Get-ReparsePointStatus -Path $dir) -ne 'Normal') {
                    $script:SkippedCount++
                    continue
                }
                if (Test-TreeProtected -DirPath $dir -CutoffUtc $tempCutoffUtc -RootFull $buildRootFull -CheckProtectedTempName -AllowNestedReparse) {
                    $script:ProtectedCount++
                    continue
                }
                try {
                    $di = [System.IO.DirectoryInfo]::new($dir)
                    $candidates.Add([pscustomobject]@{
                        Path      = $dir
                        Subroot   = $tmpRoot
                        LastWrite = $di.LastWriteTimeUtc
                        Label     = 'Remove leaked temp directory'
                    })
                } catch {
                    $script:SkippedCount++
                }
            }
        } catch {
            Write-Warning "Cannot enumerate tmp root: $tmpRoot ($($_.Exception.Message))"
            $script:SkippedCount++
        }
    }

    if ((Test-Path -LiteralPath $rustTempRoot -PathType Container) -and -not (Test-PathChainHasReparsePoint -Path $rustTempRoot)) {
        try {
            foreach ($dir in [System.IO.Directory]::EnumerateDirectories($rustTempRoot)) {
                $name = [System.IO.Path]::GetFileName($dir)
                if ($name -notmatch '^nioh3-') {
                    continue
                }
                if ((Get-ReparsePointStatus -Path $dir) -ne 'Normal') {
                    $script:SkippedCount++
                    continue
                }
                if (Test-TreeProtected -DirPath $dir -CutoffUtc $tempCutoffUtc -RootFull $buildRootFull -AllowNestedReparse) {
                    $script:ProtectedCount++
                    continue
                }
                try {
                    $di = [System.IO.DirectoryInfo]::new($dir)
                    $candidates.Add([pscustomobject]@{
                        Path      = $dir
                        Subroot   = $rustTempRoot
                        LastWrite = $di.LastWriteTimeUtc
                        Label     = 'Remove leaked rust-temp directory'
                    })
                } catch {
                    $script:SkippedCount++
                }
            }
        } catch {
            Write-Warning "Cannot enumerate rust-temp root: $rustTempRoot ($($_.Exception.Message))"
            $script:SkippedCount++
        }
    }

    foreach ($cand in ($candidates | Sort-Object LastWrite, Path)) {
        $state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
        if (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes) {
            $stoppedEarly = $true
            break
        }
        # Revalidate immediately before deleting.
        if (Test-TreeProtected -DirPath $cand.Path -CutoffUtc $tempCutoffUtc -RootFull $buildRootFull -CheckProtectedTempName -AllowNestedReparse) {
            $script:ProtectedCount++
            continue
        }
        $bytes = Remove-DirectorySafely -DirPath $cand.Path -AllowedSubroot $cand.Subroot -ActionLabel $cand.Label -RootFull $buildRootFull
        if ($bytes -gt 0 -or -not (Test-Path -LiteralPath $cand.Path)) {
            $stageBytes += $bytes
            $script:ReclaimedTotalBytes += $bytes
            $stageItems++
        }
    }
    Add-StageResult -StageName 'stage1_leaked_temp' -BytesReclaimed $stageBytes -ItemsRemoved $stageItems
}

# Stage 2: Leaked TLC dirs in tools\tla\check-<32hex>
$state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
if ($stoppedEarly -or (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes)) {
    $stoppedEarly = $true
    Add-StageResult -StageName 'stage2_tla_check_dirs' -BytesReclaimed 0 -ItemsRemoved 0 -SkippedBecauseWithinBudget $true
} else {
    $stageBytes = [int64]0
    $stageItems = 0
    $tlaCandidates = [System.Collections.Generic.List[object]]::new()

    if ((Test-Path -LiteralPath $tlaRoot -PathType Container) -and -not (Test-PathChainHasReparsePoint -Path $tlaRoot)) {
        try {
            foreach ($dir in [System.IO.Directory]::EnumerateDirectories($tlaRoot)) {
                $name = [System.IO.Path]::GetFileName($dir)
                if ($name -notmatch $tlcCheckDirPattern) {
                    continue
                }
                if ((Get-ReparsePointStatus -Path $dir) -ne 'Normal') {
                    $script:SkippedCount++
                    continue
                }
                if (Test-TreeProtected -DirPath $dir -CutoffUtc $tempCutoffUtc -RootFull $buildRootFull) {
                    $script:ProtectedCount++
                    continue
                }
                try {
                    $di = [System.IO.DirectoryInfo]::new($dir)
                    $tlaCandidates.Add([pscustomobject]@{
                        Path      = $dir
                        LastWrite = $di.LastWriteTimeUtc
                    })
                } catch {
                    $script:SkippedCount++
                }
            }
        } catch {
            Write-Warning "Cannot enumerate TLA root: $tlaRoot ($($_.Exception.Message))"
            $script:SkippedCount++
        }
    }

    foreach ($cand in ($tlaCandidates | Sort-Object LastWrite, Path)) {
        $state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
        if (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes) {
            $stoppedEarly = $true
            break
        }
        if (Test-TreeProtected -DirPath $cand.Path -CutoffUtc $tempCutoffUtc -RootFull $buildRootFull) {
            $script:ProtectedCount++
            continue
        }
        $bytes = Remove-DirectorySafely -DirPath $cand.Path -AllowedSubroot $tlaRoot -ActionLabel 'Remove leaked TLC check directory' -RootFull $buildRootFull
        if ($bytes -gt 0 -or -not (Test-Path -LiteralPath $cand.Path)) {
            $stageBytes += $bytes
            $script:ReclaimedTotalBytes += $bytes
            $stageItems++
        }
    }
    Add-StageResult -StageName 'stage2_tla_check_dirs' -BytesReclaimed $stageBytes -ItemsRemoved $stageItems
}

# Stage 3: Disposable isolated Cargo targets in build-cache\ or build-cache\tauri-target\
$state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
if ($stoppedEarly -or (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes)) {
    $stoppedEarly = $true
    Add-StageResult -StageName 'stage3_isolated_targets' -BytesReclaimed 0 -ItemsRemoved 0 -SkippedBecauseWithinBudget $true
} else {
    $stageBytes = [int64]0
    $stageItems = 0
    $targetCandidates = [System.Collections.Generic.List[object]]::new()
    $tauriTargetRoot = Join-Path $buildCacheRoot 'tauri-target'

    foreach ($scanRoot in @($buildCacheRoot, $tauriTargetRoot)) {
        if (-not (Test-Path -LiteralPath $scanRoot -PathType Container)) { continue }
        if (Test-PathChainHasReparsePoint -Path $scanRoot) {
            Write-Warning "Skipping reparse-point scan root in Stage 3: $scanRoot"
            $script:SkippedCount++
            continue
        }
        try {
            foreach ($dir in [System.IO.Directory]::EnumerateDirectories($scanRoot)) {
                if (-not (Test-IsDisposableTargetCandidate -DirPath $dir)) { continue }
                if ((Get-ReparsePointStatus -Path $dir) -ne 'Normal') {
                    $script:SkippedCount++
                    continue
                }
                try {
                    $di = [System.IO.DirectoryInfo]::new($dir)
                    $targetCandidates.Add([pscustomobject]@{
                        Path      = $dir
                        LastWrite = $di.LastWriteTimeUtc
                    })
                } catch {
                    $script:SkippedCount++
                }
            }
        } catch {
            Write-Warning "Cannot enumerate Stage 3 root: $scanRoot ($($_.Exception.Message))"
            $script:SkippedCount++
        }
    }

    foreach ($cand in ($targetCandidates | Sort-Object LastWrite, Path)) {
        $state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
        if (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes) {
            $stoppedEarly = $true
            break
        }

        $lockCtx = Enter-CargoTargetLock -TargetDir $cand.Path -RootFull $buildRootFull -IsWhatIf ([bool]$WhatIfPreference)
        if ($null -eq $lockCtx) {
            Write-Warning "Skipping locked or redirected disposable Cargo target: $($cand.Path)"
            $script:SkippedCount++
            continue
        }

        $bytes = [int64]0
        $eligibleForCleanup = $false
        $lockPathsToClean = @()
        try {
            $procStatus = Get-ActiveProcessStatus
            $block = Test-ProcessBlocksTarget -ProcessStatus $procStatus -TargetDir $cand.Path
            if ($block.Blocked) {
                Write-Warning "Skipping disposable Cargo target ($($block.Reason)): $($cand.Path)"
                $script:SkippedCount++
                continue
            }
            # Fail-closed descendant protection scan UNDER the target lock.
            if (Test-TreeProtected -DirPath $cand.Path -CutoffUtc $tempCutoffUtc -RootFull $buildRootFull) {
                $script:ProtectedCount++
                continue
            }
            $eligibleForCleanup = $true
            $lockPathsToClean = @($lockCtx.LockPaths)
            $bytes = Remove-DirectorySafely -DirPath $cand.Path -AllowedSubroot $buildCacheRoot -ActionLabel 'Remove disposable isolated Cargo target' -RootFull $buildRootFull -PreservePaths $lockCtx.LockPaths
        } finally {
            Exit-CargoTargetLock -LockContext $lockCtx
        }

        # After releasing held lock handles on a clean disposable target, remove empty lock files and empty dirs.
        if ($eligibleForCleanup -and -not $WhatIfPreference -and $lockPathsToClean.Count -gt 0 -and (Test-Path -LiteralPath $cand.Path -PathType Container)) {
            $postProcStatus = Get-ActiveProcessStatus
            $postBlock = Test-ProcessBlocksTarget -ProcessStatus $postProcStatus -TargetDir $cand.Path
            if (-not $postBlock.Blocked -and -not (Test-PathChainHasReparsePoint -Path $cand.Path)) {
                $lockSet = [System.Collections.Generic.HashSet[string]]::new($pathComparer)
                foreach ($lp in $lockPathsToClean) { $null = $lockSet.Add($lp) }
                $onlyLocksRemain = $true
                try {
                    foreach ($f in [System.IO.Directory]::EnumerateFiles($cand.Path, '*', [System.IO.SearchOption]::AllDirectories)) {
                        if (-not $lockSet.Contains((Get-NormalizedFullPath -Path $f))) {
                            $onlyLocksRemain = $false
                            break
                        }
                    }
                } catch {
                    $onlyLocksRemain = $false
                }
                if ($onlyLocksRemain) {
                    foreach ($lp in $lockPathsToClean) {
                        if (Test-Path -LiteralPath $lp -PathType Leaf) {
                            $bytes += Remove-FileSafely -FilePath $lp -AllowedSubroot $buildCacheRoot -ActionLabel 'Remove disposable target lock file' -RootFull $buildRootFull
                        }
                    }
                    foreach ($emptyDir in @(
                        (Join-Path $cand.Path 'debug'),
                        (Join-Path $cand.Path 'release'),
                        $cand.Path
                    )) {
                        if ((Test-Path -LiteralPath $emptyDir -PathType Container) -and -not (Test-PathChainHasReparsePoint -Path $emptyDir)) {
                            try {
                                $hasEntries = [System.Linq.Enumerable]::Any([System.IO.Directory]::EnumerateFileSystemEntries($emptyDir))
                                if (-not $hasEntries) {
                                    [System.IO.Directory]::Delete($emptyDir, $false)
                                }
                            } catch {}
                        }
                    }
                }
            }
        }

        if ($eligibleForCleanup -and ($bytes -gt 0 -or -not (Test-Path -LiteralPath $cand.Path))) {
            $stageBytes += $bytes
            $script:ReclaimedTotalBytes += $bytes
            $stageItems++
        }
    }
    Add-StageResult -StageName 'stage3_isolated_targets' -BytesReclaimed $stageBytes -ItemsRemoved $stageItems
}

# Collect active primary Cargo target dirs for Stages 4-6.
$cargoTargets = [System.Collections.Generic.List[string]]::new()
if ((Test-Path -LiteralPath $buildCacheRoot -PathType Container) -and -not (Test-PathChainHasReparsePoint -Path $buildCacheRoot)) {
    try {
        foreach ($dir in [System.IO.Directory]::EnumerateDirectories($buildCacheRoot)) {
            $name = [System.IO.Path]::GetFileName($dir)
            if ($name -eq 'rust-temp') { continue }
            if ((Get-ReparsePointStatus -Path $dir) -ne 'Normal') { continue }
            if (Test-IsDisposableTargetCandidate -DirPath $dir) { continue }
            if ((Test-Path -LiteralPath (Join-Path $dir 'debug') -PathType Container) -or
                (Test-Path -LiteralPath (Join-Path $dir 'release') -PathType Container)) {
                $cargoTargets.Add($dir)
            }
        }
    } catch {
        Write-Warning "Cannot enumerate Cargo targets in build-cache: $($_.Exception.Message)"
        $script:SkippedCount++
    }
}

# Stage 4: Cargo incremental\* pruning (per-target lock held throughout mutation)
$state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
if ($stoppedEarly -or (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes)) {
    $stoppedEarly = $true
    Add-StageResult -StageName 'stage4_incremental' -BytesReclaimed 0 -ItemsRemoved 0 -SkippedBecauseWithinBudget $true
} else {
    $stageBytes = [int64]0
    $stageItems = 0

    foreach ($target in $cargoTargets) {
        if ($stoppedEarly) { break }
        $lockCtx = Enter-CargoTargetLock -TargetDir $target -RootFull $buildRootFull -CreatePrimaryLock -IsWhatIf ([bool]$WhatIfPreference)
        if ($null -eq $lockCtx) {
            Write-Warning "Skipping locked or redirected Cargo target for incremental pruning: $target"
            $script:SkippedCount++
            continue
        }
        try {
            $procStatus = Get-ActiveProcessStatus
            $block = Test-ProcessBlocksTarget -ProcessStatus $procStatus -TargetDir $target
            if ($block.Blocked) {
                Write-Warning "Skipping Cargo target for incremental pruning ($($block.Reason)): $target"
                $script:SkippedCount++
                continue
            }

            $incCandidates = [System.Collections.Generic.List[object]]::new()
            foreach ($profile in @('debug', 'release')) {
                $incDir = Join-Path (Join-Path $target $profile) 'incremental'
                if (-not (Test-Path -LiteralPath $incDir -PathType Container)) { continue }
                if (Test-PathChainHasReparsePoint -Path $incDir) { continue }
                try {
                    foreach ($session in [System.IO.Directory]::EnumerateDirectories($incDir)) {
                        if ((Get-ReparsePointStatus -Path $session) -ne 'Normal') {
                            $script:SkippedCount++
                            continue
                        }
                        if (Test-TreeProtected -DirPath $session -CutoffUtc $tempCutoffUtc -RootFull $buildRootFull) {
                            $script:ProtectedCount++
                            continue
                        }
                        try {
                            $di = [System.IO.DirectoryInfo]::new($session)
                            $isStale = $di.LastWriteTimeUtc -lt $ageCutoffUtc
                            $eligibleWhenOverBudget = $Aggressive -or ($di.LastWriteTimeUtc -lt $tempCutoffUtc)
                            if ($isStale -or $eligibleWhenOverBudget) {
                                $incCandidates.Add([pscustomobject]@{
                                    Path      = $session
                                    Subroot   = $incDir
                                    LastWrite = $di.LastWriteTimeUtc
                                    IsStale   = $isStale
                                })
                            } else {
                                $script:ProtectedCount++
                            }
                        } catch {
                            $script:SkippedCount++
                        }
                    }
                } catch {
                    Write-Warning "Cannot enumerate incremental dir: $incDir ($($_.Exception.Message))"
                    $script:SkippedCount++
                }
            }

            foreach ($cand in ($incCandidates | Sort-Object @{ Expression = 'IsStale'; Descending = $true }, LastWrite, Path)) {
                $state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
                if (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes) {
                    $stoppedEarly = $true
                    break
                }
                if (Test-TreeProtected -DirPath $cand.Path -CutoffUtc $tempCutoffUtc -RootFull $buildRootFull) {
                    $script:ProtectedCount++
                    continue
                }
                $bytes = Remove-DirectorySafely -DirPath $cand.Path -AllowedSubroot $cand.Subroot -ActionLabel 'Remove Cargo incremental session' -RootFull $buildRootFull -PreservePaths $lockCtx.LockPaths
                if ($bytes -gt 0 -or -not (Test-Path -LiteralPath $cand.Path)) {
                    $stageBytes += $bytes
                    $script:ReclaimedTotalBytes += $bytes
                    $stageItems++
                }
            }
        } finally {
            Exit-CargoTargetLock -LockContext $lockCtx
        }
    }
    Add-StageResult -StageName 'stage4_incremental' -BytesReclaimed $stageBytes -ItemsRemoved $stageItems
}

# Stage 5: Cargo deps\ superseded atomic (crate, hash) set deduplication (per-target lock held)
$state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
if ($stoppedEarly -or (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes)) {
    $stoppedEarly = $true
    Add-StageResult -StageName 'stage5_deps_dedup' -BytesReclaimed 0 -ItemsRemoved 0 -SkippedBecauseWithinBudget $true
} else {
    $stageBytes = [int64]0
    $stageItems = 0

    foreach ($target in $cargoTargets) {
        if ($stoppedEarly) { break }
        $lockCtx = Enter-CargoTargetLock -TargetDir $target -RootFull $buildRootFull -CreatePrimaryLock -IsWhatIf ([bool]$WhatIfPreference)
        if ($null -eq $lockCtx) {
            Write-Warning "Skipping locked or redirected Cargo target for deps deduplication: $target"
            $script:SkippedCount++
            continue
        }
        try {
            $procStatus = Get-ActiveProcessStatus
            $block = Test-ProcessBlocksTarget -ProcessStatus $procStatus -TargetDir $target
            if ($block.Blocked) {
                Write-Warning "Skipping Cargo target for deps deduplication ($($block.Reason)): $target"
                $script:SkippedCount++
                continue
            }

            $evictQueue = [System.Collections.Generic.List[object]]::new()
            foreach ($profile in @('debug', 'release')) {
                $depsDir = Join-Path (Join-Path $target $profile) 'deps'
                if (-not (Test-Path -LiteralPath $depsDir -PathType Container)) { continue }
                if (Test-PathChainHasReparsePoint -Path $depsDir) { continue }

                $setsByKey = Get-DepsHashSets -DepsDir $depsDir -RootFull $buildRootFull -CutoffUtc $tempCutoffUtc
                if ($null -eq $setsByKey) {
                    $script:SkippedCount++
                    continue
                }

                # Group hash-sets that have at least one primary artifact by crate_stem.
                $setsByCrate = [System.Collections.Generic.Dictionary[string, System.Collections.Generic.List[object]]]::new($pathComparer)
                foreach ($setObj in $setsByKey.Values) {
                    if ($setObj.Primaries.Count -eq 0) {
                        continue
                    }
                    if (-not $setsByCrate.ContainsKey($setObj.Crate)) {
                        $setsByCrate[$setObj.Crate] = [System.Collections.Generic.List[object]]::new()
                    }
                    $setsByCrate[$setObj.Crate].Add($setObj)
                }

                foreach ($kvp in $setsByCrate.GetEnumerator()) {
                    $orderedSets = @($kvp.Value | Sort-Object @{ Expression = 'MaxLastWrite'; Descending = $true }, @{ Expression = 'Hash'; Descending = $true })
                    if ($orderedSets.Count -le 1) {
                        continue
                    }
                    # Always keep the newest complete hash-set for this crate (by max mtime across the set).
                    for ($i = 1; $i -lt $orderedSets.Count; $i++) {
                        $candidateSet = $orderedSets[$i]
                        if ($candidateSet.AnyRecent -or $candidateSet.Unsafe -or $candidateSet.HasProtected) {
                            $script:ProtectedCount++
                            continue
                        }
                        $evictQueue.Add([pscustomobject]@{
                            DepsDir = $depsDir
                            HashSet = $candidateSet
                        })
                    }
                }
            }

            foreach ($item in ($evictQueue | Sort-Object { $_.HashSet.MaxLastWrite }, { $_.HashSet.Crate }, { $_.HashSet.Hash })) {
                $state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
                if (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes) {
                    $stoppedEarly = $true
                    break
                }
                $res = Remove-DepsHashSetAtomically -HashSet $item.HashSet -DepsDir $item.DepsDir -RootFull $buildRootFull -CutoffUtc $tempCutoffUtc -AgeCutoffUtc $null -PrimaryLabel 'Remove superseded Cargo deps artifact' -SidecarLabel 'Remove superseded Cargo deps sidecar' -PreservePaths $lockCtx.LockPaths
                if ($res.Bytes -gt 0 -or $res.Evicted) {
                    $stageBytes += $res.Bytes
                    $script:ReclaimedTotalBytes += $res.Bytes
                    if ($res.Evicted) {
                        $stageItems++
                    }
                }
            }
        } finally {
            Exit-CargoTargetLock -LockContext $lockCtx
        }
    }
    Add-StageResult -StageName 'stage5_deps_dedup' -BytesReclaimed $stageBytes -ItemsRemoved $stageItems
}

# Stage 6: Age eviction (debug\examples\* then known hash-suffixed debug\deps\* sets older than MaxAgeDays; -Aggressive may remove debug\)
$state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
if ($stoppedEarly -or (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes)) {
    $stoppedEarly = $true
    Add-StageResult -StageName 'stage6_age_eviction' -BytesReclaimed 0 -ItemsRemoved 0 -SkippedBecauseWithinBudget $true
} else {
    $stageBytes = [int64]0
    $stageItems = 0

    foreach ($target in $cargoTargets) {
        if ($stoppedEarly) { break }
        $lockCtx = Enter-CargoTargetLock -TargetDir $target -RootFull $buildRootFull -CreatePrimaryLock -IsWhatIf ([bool]$WhatIfPreference)
        if ($null -eq $lockCtx) {
            Write-Warning "Skipping locked or redirected Cargo target for stage 6 eviction: $target"
            $script:SkippedCount++
            continue
        }
        try {
            $procStatus = Get-ActiveProcessStatus
            $block = Test-ProcessBlocksTarget -ProcessStatus $procStatus -TargetDir $target
            if ($block.Blocked) {
                Write-Warning "Skipping Cargo target for stage 6 eviction ($($block.Reason)): $target"
                $script:SkippedCount++
                continue
            }

            # 6a. debug\examples\*
            $examplesDir = Join-Path (Join-Path $target 'debug') 'examples'
            if ((Test-Path -LiteralPath $examplesDir -PathType Container) -and -not (Test-PathChainHasReparsePoint -Path $examplesDir)) {
                $oldExamples = [System.Collections.Generic.List[object]]::new()
                try {
                    foreach ($file in [System.IO.Directory]::EnumerateFiles($examplesDir)) {
                        if ((Get-ReparsePointStatus -Path $file) -ne 'Normal') { continue }
                        if (Test-IsProtectedFilePath -FilePath $file -RootFull $buildRootFull) {
                            $script:ProtectedCount++
                            continue
                        }
                        try {
                            $fi = [System.IO.FileInfo]::new($file)
                            if ($fi.LastWriteTimeUtc -lt $ageCutoffUtc -and $fi.LastWriteTimeUtc -lt $tempCutoffUtc) {
                                $oldExamples.Add([pscustomobject]@{
                                    Path      = $file
                                    LastWrite = $fi.LastWriteTimeUtc
                                })
                            }
                        } catch {
                            $script:SkippedCount++
                        }
                    }
                } catch {
                    Write-Warning "Cannot enumerate debug\examples: $examplesDir ($($_.Exception.Message))"
                    $script:SkippedCount++
                }

                foreach ($f in ($oldExamples | Sort-Object LastWrite, Path)) {
                    $state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
                    if (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes) {
                        $stoppedEarly = $true
                        break
                    }
                    $bytes = Remove-FileSafely -FilePath $f.Path -AllowedSubroot $examplesDir -ActionLabel 'Evict stale debug/examples artifact' -RootFull $buildRootFull -PreservePaths $lockCtx.LockPaths
                    if ($bytes -gt 0 -or -not (Test-Path -LiteralPath $f.Path)) {
                        $stageBytes += $bytes
                        $script:ReclaimedTotalBytes += $bytes
                        $stageItems++
                    }
                }
            }
            if ($stoppedEarly) { break }

            # 6b. debug\deps\* — ONLY known hash-suffixed disposable outputs as atomic hash-sets.
            $debugDepsDir = Join-Path (Join-Path $target 'debug') 'deps'
            if ((Test-Path -LiteralPath $debugDepsDir -PathType Container) -and -not (Test-PathChainHasReparsePoint -Path $debugDepsDir)) {
                $setsByKey = Get-DepsHashSets -DepsDir $debugDepsDir -RootFull $buildRootFull -CutoffUtc $tempCutoffUtc -AgeCutoffUtc $ageCutoffUtc
                if ($null -eq $setsByKey) {
                    $script:SkippedCount++
                } else {
                    $evictSets = @($setsByKey.Values | Where-Object {
                        $_.AllOlderThanAge -and -not $_.AnyRecent -and -not $_.Unsafe -and -not $_.HasProtected
                    } | Sort-Object MaxLastWrite, Crate, Hash)

                    foreach ($setObj in $evictSets) {
                        $state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
                        if (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes) {
                            $stoppedEarly = $true
                            break
                        }
                        $res = Remove-DepsHashSetAtomically -HashSet $setObj -DepsDir $debugDepsDir -RootFull $buildRootFull -CutoffUtc $tempCutoffUtc -AgeCutoffUtc $ageCutoffUtc -PrimaryLabel 'Evict stale debug/deps artifact' -SidecarLabel 'Evict stale debug/deps sidecar' -PreservePaths $lockCtx.LockPaths
                        if ($res.Bytes -gt 0 -or $res.Evicted) {
                            $stageBytes += $res.Bytes
                            $script:ReclaimedTotalBytes += $res.Bytes
                            if ($res.Evicted) {
                                $stageItems++
                            }
                        }
                    }
                }
            }
            if ($stoppedEarly) { break }

            # 6c. -Aggressive: may remove debug\, still strictly fail-closed on protected files/recent descendants/reparse points.
            if ($Aggressive) {
                $state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
                if (-not (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes)) {
                    $debugDir = Join-Path $target 'debug'
                    if ((Test-Path -LiteralPath $debugDir -PathType Container) -and -not (Test-PathChainHasReparsePoint -Path $debugDir)) {
                        if (Test-TreeProtected -DirPath $debugDir -CutoffUtc $tempCutoffUtc -RootFull $buildRootFull) {
                            $script:ProtectedCount++
                        } else {
                            $bytes = Remove-DirectorySafely -DirPath $debugDir -AllowedSubroot $target -ActionLabel 'Aggressive remove unlocked debug target' -RootFull $buildRootFull -PreservePaths $lockCtx.LockPaths
                            if ($bytes -gt 0 -or -not (Test-Path -LiteralPath $debugDir)) {
                                $stageBytes += $bytes
                                $script:ReclaimedTotalBytes += $bytes
                                $stageItems++
                            }
                        }
                    }
                }
            }
        } finally {
            Exit-CargoTargetLock -LockContext $lockCtx
        }
    }
    Add-StageResult -StageName 'stage6_age_eviction' -BytesReclaimed $stageBytes -ItemsRemoved $stageItems
}

$afterFreeBytes = if ($WhatIfPreference) {
    $beforeFreeBytes + $script:ReclaimedTotalBytes
} else {
    Get-VolumeFreeBytes -RootFull $buildRootFull
}
$afterCacheBytes = if ($WhatIfPreference) {
    [math]::Max([int64]0, $beforeCacheBytes - $script:ReclaimedTotalBytes)
} else {
    Get-TrackedCacheBytes -RootFull $buildRootFull
}

$summary = [pscustomobject]@{
    buildRoot       = $buildRootFull
    whatIf          = [bool]$WhatIfPreference
    aggressive      = [bool]$Aggressive
    maxCacheGiB     = $MaxCacheGiB
    minFreeGiB      = $MinFreeGiB
    maxAgeDays      = $MaxAgeDays
    minTempAgeHours = $MinTempAgeHours
    beforeFreeGiB   = [math]::Round($beforeFreeBytes / 1GB, 3)
    afterFreeGiB    = [math]::Round($afterFreeBytes / 1GB, 3)
    beforeCacheGiB  = [math]::Round($beforeCacheBytes / 1GB, 3)
    afterCacheGiB   = [math]::Round($afterCacheBytes / 1GB, 3)
    reclaimedBytes  = $script:ReclaimedTotalBytes
    reclaimedGiB    = [math]::Round($script:ReclaimedTotalBytes / 1GB, 3)
    skippedCount    = $script:SkippedCount
    protectedCount  = $script:ProtectedCount
    stages          = @($script:StageResults)
}

if ($Json) {
    Write-Output ($summary | ConvertTo-Json -Depth 5)
} elseif (-not $Quiet) {
    $modeLabel = if ($WhatIfPreference) { 'DRY-RUN (WhatIf)' } else { 'APPLIED' }
    Write-Host "prune_build_cache [$modeLabel] root=$buildRootFull"
    Write-Host ("  Free GiB : {0:N3} -> {1:N3} (target >= {2:N2})" -f $summary.beforeFreeGiB, $summary.afterFreeGiB, $MinFreeGiB)
    Write-Host ("  Cache GiB: {0:N3} -> {1:N3} (target <= {2:N2})" -f $summary.beforeCacheGiB, $summary.afterCacheGiB, $MaxCacheGiB)
    Write-Host ("  Reclaimed: {0:N3} GiB ({1:N0} bytes) | skipped={2} | protected={3}" -f $summary.reclaimedGiB, $summary.reclaimedBytes, $summary.skippedCount, $summary.protectedCount)
    foreach ($s in $summary.stages) {
        $note = if ($s.skippedBecauseWithinBudget) { ' (skipped: within budget)' } else { '' }
        Write-Host ("    - {0}: {1:N2} MiB ({2} items){3}" -f $s.stage, $s.reclaimedMiB, $s.itemsRemoved, $note)
    }
}

exit 0
