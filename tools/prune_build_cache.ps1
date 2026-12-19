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

$pathComparison = if ($IsWindows -or $env:OS -eq 'Windows_NT') {
    [System.StringComparison]::OrdinalIgnoreCase
} else {
    [System.StringComparison]::Ordinal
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

# Strictly match disposable isolated Cargo targets.
$disposableTargetPattern = '^(?:protected-pc30001-|.*-target-)'
$primaryTargetNames = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::OrdinalIgnoreCase)
$null = $primaryTargetNames.Add('tauri-target')
$null = $primaryTargetNames.Add('python-tests')

# Cargo deps primary artifacts subject to superseded-hash deduplication.
$depsArtifactPattern = '^(?<crate>.+)-(?<hash>[0-9a-f]{16})\.(?<ext>rlib|rmeta|pdb|exe|dll|o)$'
$depsSidecarExtensions = @('.d', '.exp', '.lib')

# Processes that may hold locks or execute binaries inside a Cargo target dir.
$activeProcessNames = @(
    'cargo',
    'rustc',
    'link',
    'nioh3-studio',
    'nioh3-protected-worker',
    'nioh3-readonly-worker'
)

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

function Test-IsReparsePoint {
    param([string]$Path)
    try {
        $attr = [System.IO.File]::GetAttributes($Path)
        return (($attr -band [System.IO.FileAttributes]::ReparsePoint) -ne 0)
    } catch {
        return $true
    }
}

function Test-HasReparseAncestorInRoot {
    param(
        [string]$Path,
        [string]$StopAtRoot
    )
    $rootFull = Get-NormalizedFullPath -Path $StopAtRoot
    $curr = Get-NormalizedFullPath -Path $Path
    while ($true) {
        if (Test-IsReparsePoint -Path $curr) {
            return $true
        }
        if ([string]::Equals($curr, $rootFull, $pathComparison)) {
            return $false
        }
        $parent = [System.IO.Path]::GetDirectoryName($curr)
        if ([string]::IsNullOrWhiteSpace($parent) -or [string]::Equals($parent, $curr, $pathComparison)) {
            return $false
        }
        $curr = $parent
    }
}

function Get-DirectorySizeNoReparse {
    param([string]$Path)
    $total = [int64]0
    if (-not (Test-Path -LiteralPath $Path -PathType Container)) {
        return $total
    }
    if (Test-IsReparsePoint -Path $Path) {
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
        try {
            foreach ($file in [System.IO.Directory]::EnumerateFiles($dir, '*', $enumOpts)) {
                try {
                    $fi = [System.IO.FileInfo]::new($file)
                    if (($fi.Attributes -band [System.IO.FileAttributes]::ReparsePoint) -eq 0) {
                        $total += $fi.Length
                    }
                } catch {}
            }
            foreach ($sub in [System.IO.Directory]::EnumerateDirectories($dir, '*', $enumOpts)) {
                if (-not (Test-IsReparsePoint -Path $sub)) {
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
    if ((Test-Path -LiteralPath $buildCacheDir -PathType Container) -and -not (Test-IsReparsePoint -Path $buildCacheDir)) {
        $total += Get-DirectorySizeNoReparse -Path $buildCacheDir
    }
    $tmpDir = Join-Path $RootFull 'tmp'
    if ((Test-Path -LiteralPath $tmpDir -PathType Container) -and -not (Test-IsReparsePoint -Path $tmpDir)) {
        $total += Get-DirectorySizeNoReparse -Path $tmpDir
    }
    $tlaDir = Join-Path (Join-Path $RootFull 'tools') 'tla'
    if ((Test-Path -LiteralPath $tlaDir -PathType Container) -and -not (Test-IsReparsePoint -Path $tlaDir)) {
        try {
            foreach ($entry in [System.IO.Directory]::EnumerateDirectories($tlaDir)) {
                $name = [System.IO.Path]::GetFileName($entry)
                if ($name -match $tlcCheckDirPattern -and -not (Test-IsReparsePoint -Path $entry)) {
                    $total += Get-DirectorySizeNoReparse -Path $entry
                }
            }
        } catch {}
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

function Get-ActiveProcessHints {
    $hints = [System.Collections.Generic.List[string]]::new()
    try {
        $procs = Get-Process -Name $activeProcessNames -ErrorAction SilentlyContinue
        if (-not $procs) {
            return $hints
        }
        foreach ($proc in $procs) {
            try {
                if (-not [string]::IsNullOrWhiteSpace($proc.Path)) {
                    $hints.Add($proc.Path)
                }
            } catch {}
        }
        $ids = @($procs | ForEach-Object { $_.Id })
        if ($ids.Count -gt 0 -and ($IsWindows -or $env:OS -eq 'Windows_NT')) {
            try {
                $filter = ($ids | ForEach-Object { "ProcessId=$_" }) -join ' OR '
                $wmiProcs = Get-CimInstance -ClassName Win32_Process -Filter $filter -ErrorAction SilentlyContinue
                foreach ($wp in $wmiProcs) {
                    if (-not [string]::IsNullOrWhiteSpace($wp.ExecutablePath)) {
                        $hints.Add($wp.ExecutablePath)
                    }
                    if (-not [string]::IsNullOrWhiteSpace($wp.CommandLine)) {
                        $hints.Add($wp.CommandLine)
                    }
                }
            } catch {}
        }
    } catch {}
    return $hints
}

function Test-CargoTargetInUse {
    param(
        [string]$TargetDir,
        [System.Collections.Generic.List[string]]$ProcessHints
    )
    $targetNorm = Get-NormalizedFullPath -Path $TargetDir
    $targetSlash = $targetNorm.Replace('\', '/')

    foreach ($hint in $ProcessHints) {
        if ($hint.IndexOf($targetNorm, $pathComparison) -ge 0 -or
            $hint.IndexOf($targetSlash, $pathComparison) -ge 0) {
            return $true
        }
    }

    $lockCandidates = @(
        (Join-Path $targetNorm '.cargo-lock'),
        (Join-Path $targetNorm '.cargo-build-lock'),
        (Join-Path (Join-Path $targetNorm 'debug') '.cargo-lock'),
        (Join-Path (Join-Path $targetNorm 'debug') '.cargo-build-lock'),
        (Join-Path (Join-Path $targetNorm 'release') '.cargo-lock'),
        (Join-Path (Join-Path $targetNorm 'release') '.cargo-build-lock')
    )
    foreach ($lockFile in $lockCandidates) {
        if (-not (Test-Path -LiteralPath $lockFile -PathType Leaf)) {
            continue
        }
        if (Test-IsReparsePoint -Path $lockFile) {
            return $true
        }
        $stream = $null
        try {
            $stream = [System.IO.File]::Open(
                $lockFile,
                [System.IO.FileMode]::Open,
                [System.IO.FileAccess]::ReadWrite,
                [System.IO.FileShare]::None
            )
        } catch [System.IO.IOException] {
            return $true
        } catch [System.UnauthorizedAccessException] {
            return $true
        } finally {
            if ($null -ne $stream) {
                $stream.Dispose()
            }
        }
    }
    return $false
}

function Test-ProtectedTempTree {
    param(
        [string]$DirPath,
        [DateTime]$CutoffUtc
    )
    $name = [System.IO.Path]::GetFileName($DirPath)
    if ($protectedTempNames.Contains($name)) {
        return $true
    }
    try {
        $dirInfo = [System.IO.DirectoryInfo]::new($DirPath)
        if ($dirInfo.LastWriteTimeUtc -ge $CutoffUtc) {
            return $true
        }
    } catch {
        return $true
    }

    # Recursively inspect (without following reparse points) for protected markers
    # or recently modified descendants.
    $stack = [System.Collections.Generic.Stack[string]]::new()
    $stack.Push($DirPath)
    $enumOpts = [System.IO.EnumerationOptions]::new()
    $enumOpts.RecurseSubdirectories = $false
    $enumOpts.IgnoreInaccessible = $true
    $enumOpts.AttributesToSkip = [System.IO.FileAttributes]::None
    while ($stack.Count -gt 0) {
        $curr = $stack.Pop()
        try {
            foreach ($file in [System.IO.Directory]::EnumerateFiles($curr, '*', $enumOpts)) {
                $fileName = [System.IO.Path]::GetFileName($file)
                if ($fileName.EndsWith('.patch', [System.StringComparison]::OrdinalIgnoreCase) -or
                    $fileName.EndsWith('_RECEIPT.json', [System.StringComparison]::OrdinalIgnoreCase)) {
                    return $true
                }
                if (Test-IsReparsePoint -Path $file) {
                    continue
                }
                try {
                    $fi = [System.IO.FileInfo]::new($file)
                    if ($fi.LastWriteTimeUtc -ge $CutoffUtc) {
                        return $true
                    }
                } catch {}
            }
            foreach ($sub in [System.IO.Directory]::EnumerateDirectories($curr, '*', $enumOpts)) {
                if (Test-IsReparsePoint -Path $sub) {
                    continue
                }
                try {
                    $si = [System.IO.DirectoryInfo]::new($sub)
                    if ($si.LastWriteTimeUtc -ge $CutoffUtc) {
                        return $true
                    }
                } catch {}
                $stack.Push($sub)
            }
        } catch {}
    }
    return $false
}

function Remove-FileSafely {
    param(
        [string]$FilePath,
        [string]$AllowedSubroot,
        [string]$ActionLabel,
        [string]$RootFull
    )
    if (-not (Test-PathStrictlyInside -CandidatePath $FilePath -ParentPath $AllowedSubroot)) {
        $script:ProtectedCount++
        return [int64]0
    }
    if (-not (Test-Path -LiteralPath $FilePath -PathType Leaf)) {
        return [int64]0
    }
    if (Test-HasReparseAncestorInRoot -Path $FilePath -StopAtRoot $RootFull) {
        $script:SkippedCount++
        return [int64]0
    }
    $size = [int64]0
    try {
        $fi = [System.IO.FileInfo]::new($FilePath)
        $size = $fi.Length
    } catch {
        $script:SkippedCount++
        return [int64]0
    }

    if (-not $PSCmdlet.ShouldProcess($FilePath, $ActionLabel)) {
        if ($WhatIfPreference) {
            return $size
        }
        $script:SkippedCount++
        return [int64]0
    }

    try {
        [System.IO.File]::Delete($FilePath)
        return $size
    } catch [System.UnauthorizedAccessException] {
        try {
            $attr = [System.IO.File]::GetAttributes($FilePath)
            if (($attr -band [System.IO.FileAttributes]::ReadOnly) -ne 0) {
                [System.IO.File]::SetAttributes($FilePath, ($attr -band (-bnot [System.IO.FileAttributes]::ReadOnly)))
                [System.IO.File]::Delete($FilePath)
                return $size
            }
        } catch {}
        Write-Warning "Skipping locked/unwritable file: $FilePath ($($_.Exception.Message))"
        $script:SkippedCount++
        return [int64]0
    } catch {
        Write-Warning "Skipping file: $FilePath ($($_.Exception.Message))"
        $script:SkippedCount++
        return [int64]0
    }
}

function Remove-DirectorySafely {
    param(
        [string]$DirPath,
        [string]$AllowedSubroot,
        [string]$ActionLabel,
        [string]$RootFull
    )
    if (-not (Test-PathStrictlyInside -CandidatePath $DirPath -ParentPath $AllowedSubroot)) {
        $script:ProtectedCount++
        return [int64]0
    }
    if (-not (Test-Path -LiteralPath $DirPath -PathType Container)) {
        return [int64]0
    }
    if (Test-HasReparseAncestorInRoot -Path $DirPath -StopAtRoot $RootFull) {
        Write-Warning "Skipping reparse point directory: $DirPath"
        $script:SkippedCount++
        return [int64]0
    }

    if (-not $PSCmdlet.ShouldProcess($DirPath, $ActionLabel)) {
        if ($WhatIfPreference) {
            return (Get-DirectorySizeNoReparse -Path $DirPath)
        }
        $script:SkippedCount++
        return [int64]0
    }

    # Walk bottom-up explicitly without following or deleting reparse points.
    $reclaimed = [int64]0
    $stack = [System.Collections.Generic.Stack[object]]::new()
    $stack.Push([pscustomobject]@{ Path = $DirPath; Expanded = $false })
    $enumOpts = [System.IO.EnumerationOptions]::new()
    $enumOpts.RecurseSubdirectories = $false
    $enumOpts.IgnoreInaccessible = $true
    $enumOpts.AttributesToSkip = [System.IO.FileAttributes]::None

    while ($stack.Count -gt 0) {
        $item = $stack.Pop()
        $curr = $item.Path
        if (Test-IsReparsePoint -Path $curr) {
            Write-Warning "Skipping nested reparse point: $curr"
            $script:SkippedCount++
            continue
        }
        if (-not $item.Expanded) {
            $stack.Push([pscustomobject]@{ Path = $curr; Expanded = $true })
            try {
                foreach ($sub in [System.IO.Directory]::EnumerateDirectories($curr, '*', $enumOpts)) {
                    if (Test-IsReparsePoint -Path $sub) {
                        Write-Warning "Skipping nested reparse point directory: $sub"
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
                if (Test-IsReparsePoint -Path $file) {
                    $script:SkippedCount++
                    continue
                }
                $size = [int64]0
                try {
                    $size = ([System.IO.FileInfo]::new($file)).Length
                } catch {}
                try {
                    [System.IO.File]::Delete($file)
                    $reclaimed += $size
                } catch [System.UnauthorizedAccessException] {
                    $deleted = $false
                    try {
                        $attr = [System.IO.File]::GetAttributes($file)
                        if (($attr -band [System.IO.FileAttributes]::ReadOnly) -ne 0) {
                            [System.IO.File]::SetAttributes($file, ($attr -band (-bnot [System.IO.FileAttributes]::ReadOnly)))
                            [System.IO.File]::Delete($file)
                            $reclaimed += $size
                            $deleted = $true
                        }
                    } catch {}
                    if (-not $deleted) {
                        Write-Warning "Skipping locked/unwritable file: $file"
                        $script:SkippedCount++
                    }
                } catch {
                    Write-Warning "Skipping file: $file ($($_.Exception.Message))"
                    $script:SkippedCount++
                }
            }
        } catch {
            Write-Warning "Cannot enumerate files in: $curr ($($_.Exception.Message))"
            $script:SkippedCount++
        }

        try {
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
if (Test-IsReparsePoint -Path $buildRootFull) {
    throw "Refusing to prune a reparse point BuildRoot: $buildRootFull"
}

$maxCacheBytes = [int64][math]::Floor($MaxCacheGiB * 1GB)
$minFreeBytes = [int64][math]::Ceiling($MinFreeGiB * 1GB)

$tmpRoot = Join-Path $buildRootFull 'tmp'
$buildCacheRoot = Join-Path $buildRootFull 'build-cache'
$rustTempRoot = Join-Path $buildCacheRoot 'rust-temp'
$tlaRoot = Join-Path (Join-Path $buildRootFull 'tools') 'tla'

$beforeFreeBytes = Get-VolumeFreeBytes -RootFull $buildRootFull
$beforeCacheBytes = Get-TrackedCacheBytes -RootFull $buildRootFull
$processHints = Get-ActiveProcessHints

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

    if ((Test-Path -LiteralPath $tmpRoot -PathType Container) -and -not (Test-HasReparseAncestorInRoot -Path $tmpRoot -StopAtRoot $buildRootFull)) {
        try {
            foreach ($dir in [System.IO.Directory]::EnumerateDirectories($tmpRoot)) {
                $name = [System.IO.Path]::GetFileName($dir)
                if ($name -notmatch $leakedTempPrefixPattern) {
                    continue
                }
                if (Test-IsReparsePoint -Path $dir) {
                    $script:SkippedCount++
                    continue
                }
                if (Test-ProtectedTempTree -DirPath $dir -CutoffUtc $tempCutoffUtc) {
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
                } catch {}
            }
        } catch {}
    }

    if ((Test-Path -LiteralPath $rustTempRoot -PathType Container) -and -not (Test-HasReparseAncestorInRoot -Path $rustTempRoot -StopAtRoot $buildRootFull)) {
        try {
            foreach ($dir in [System.IO.Directory]::EnumerateDirectories($rustTempRoot)) {
                $name = [System.IO.Path]::GetFileName($dir)
                if ($name -notmatch '^nioh3-') {
                    continue
                }
                if (Test-IsReparsePoint -Path $dir) {
                    $script:SkippedCount++
                    continue
                }
                if (Test-ProtectedTempTree -DirPath $dir -CutoffUtc $tempCutoffUtc) {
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
                } catch {}
            }
        } catch {}
    }

    foreach ($cand in ($candidates | Sort-Object LastWrite, Path)) {
        $state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
        if (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes) {
            $stoppedEarly = $true
            break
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

    if ((Test-Path -LiteralPath $tlaRoot -PathType Container) -and -not (Test-HasReparseAncestorInRoot -Path $tlaRoot -StopAtRoot $buildRootFull)) {
        try {
            foreach ($dir in [System.IO.Directory]::EnumerateDirectories($tlaRoot)) {
                $name = [System.IO.Path]::GetFileName($dir)
                if ($name -notmatch $tlcCheckDirPattern) {
                    continue
                }
                if (Test-IsReparsePoint -Path $dir) {
                    $script:SkippedCount++
                    continue
                }
                try {
                    $di = [System.IO.DirectoryInfo]::new($dir)
                    if ($di.LastWriteTimeUtc -ge $tempCutoffUtc) {
                        $script:ProtectedCount++
                        continue
                    }
                    $tlaCandidates.Add([pscustomobject]@{
                        Path      = $dir
                        LastWrite = $di.LastWriteTimeUtc
                    })
                } catch {}
            }
        } catch {}
    }

    foreach ($cand in ($tlaCandidates | Sort-Object LastWrite, Path)) {
        $state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
        if (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes) {
            $stoppedEarly = $true
            break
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
        if (Test-HasReparseAncestorInRoot -Path $scanRoot -StopAtRoot $buildRootFull) { continue }
        try {
            foreach ($dir in [System.IO.Directory]::EnumerateDirectories($scanRoot)) {
                $name = [System.IO.Path]::GetFileName($dir)
                if ($primaryTargetNames.Contains($name)) { continue }
                if ($name -notmatch $disposableTargetPattern) { continue }
                if (Test-IsReparsePoint -Path $dir) {
                    $script:SkippedCount++
                    continue
                }
                try {
                    $di = [System.IO.DirectoryInfo]::new($dir)
                    if ($di.LastWriteTimeUtc -ge $tempCutoffUtc) {
                        $script:ProtectedCount++
                        continue
                    }
                    if (Test-CargoTargetInUse -TargetDir $dir -ProcessHints $processHints) {
                        $script:SkippedCount++
                        continue
                    }
                    $targetCandidates.Add([pscustomobject]@{
                        Path      = $dir
                        LastWrite = $di.LastWriteTimeUtc
                    })
                } catch {}
            }
        } catch {}
    }

    foreach ($cand in ($targetCandidates | Sort-Object LastWrite, Path)) {
        $state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
        if (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes) {
            $stoppedEarly = $true
            break
        }
        $bytes = Remove-DirectorySafely -DirPath $cand.Path -AllowedSubroot $buildCacheRoot -ActionLabel 'Remove disposable isolated Cargo target' -RootFull $buildRootFull
        if ($bytes -gt 0 -or -not (Test-Path -LiteralPath $cand.Path)) {
            $stageBytes += $bytes
            $script:ReclaimedTotalBytes += $bytes
            $stageItems++
        }
    }
    Add-StageResult -StageName 'stage3_isolated_targets' -BytesReclaimed $stageBytes -ItemsRemoved $stageItems
}

# Collect active primary Cargo target dirs for Stages 4-6.
$cargoTargets = [System.Collections.Generic.List[string]]::new()
if ((Test-Path -LiteralPath $buildCacheRoot -PathType Container) -and -not (Test-HasReparseAncestorInRoot -Path $buildCacheRoot -StopAtRoot $buildRootFull)) {
    try {
        foreach ($dir in [System.IO.Directory]::EnumerateDirectories($buildCacheRoot)) {
            $name = [System.IO.Path]::GetFileName($dir)
            if ($name -eq 'rust-temp') { continue }
            if (Test-IsReparsePoint -Path $dir) { continue }
            if ((Test-Path -LiteralPath (Join-Path $dir 'debug') -PathType Container) -or
                (Test-Path -LiteralPath (Join-Path $dir 'release') -PathType Container)) {
                $cargoTargets.Add($dir)
            }
        }
    } catch {}
}

# Stage 4: Cargo incremental\* pruning
$state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
if ($stoppedEarly -or (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes)) {
    $stoppedEarly = $true
    Add-StageResult -StageName 'stage4_incremental' -BytesReclaimed 0 -ItemsRemoved 0 -SkippedBecauseWithinBudget $true
} else {
    $stageBytes = [int64]0
    $stageItems = 0
    $incCandidates = [System.Collections.Generic.List[object]]::new()

    foreach ($target in $cargoTargets) {
        if (Test-CargoTargetInUse -TargetDir $target -ProcessHints $processHints) {
            Write-Warning "Skipping in-use Cargo target for incremental pruning: $target"
            $script:SkippedCount++
            continue
        }
        foreach ($profile in @('debug', 'release')) {
            $incDir = Join-Path (Join-Path $target $profile) 'incremental'
            if (-not (Test-Path -LiteralPath $incDir -PathType Container)) { continue }
            if (Test-HasReparseAncestorInRoot -Path $incDir -StopAtRoot $buildRootFull) { continue }
            try {
                foreach ($session in [System.IO.Directory]::EnumerateDirectories($incDir)) {
                    if (Test-IsReparsePoint -Path $session) {
                        $script:SkippedCount++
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
                    } catch {}
                }
            } catch {}
        }
    }

    foreach ($cand in ($incCandidates | Sort-Object @{ Expression = 'IsStale'; Descending = $true }, LastWrite, Path)) {
        $state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
        if (-not $cand.IsStale -and (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes)) {
            $stoppedEarly = $true
            break
        }
        if (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes) {
            $stoppedEarly = $true
            break
        }
        $bytes = Remove-DirectorySafely -DirPath $cand.Path -AllowedSubroot $cand.Subroot -ActionLabel 'Remove Cargo incremental session' -RootFull $buildRootFull
        if ($bytes -gt 0 -or -not (Test-Path -LiteralPath $cand.Path)) {
            $stageBytes += $bytes
            $script:ReclaimedTotalBytes += $bytes
            $stageItems++
        }
    }
    Add-StageResult -StageName 'stage4_incremental' -BytesReclaimed $stageBytes -ItemsRemoved $stageItems
}

# Stage 5: Cargo deps\ superseded hash deduplication (debug & release)
$state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
if ($stoppedEarly -or (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes)) {
    $stoppedEarly = $true
    Add-StageResult -StageName 'stage5_deps_dedup' -BytesReclaimed 0 -ItemsRemoved 0 -SkippedBecauseWithinBudget $true
} else {
    $stageBytes = [int64]0
    $stageItems = 0
    $depFilesToDelete = [System.Collections.Generic.List[object]]::new()

    foreach ($target in $cargoTargets) {
        if (Test-CargoTargetInUse -TargetDir $target -ProcessHints $processHints) {
            Write-Warning "Skipping in-use Cargo target for deps deduplication: $target"
            $script:SkippedCount++
            continue
        }
        foreach ($profile in @('debug', 'release')) {
            $depsDir = Join-Path (Join-Path $target $profile) 'deps'
            if (-not (Test-Path -LiteralPath $depsDir -PathType Container)) { continue }
            if (Test-HasReparseAncestorInRoot -Path $depsDir -StopAtRoot $buildRootFull) { continue }

            $groups = @{}
            $keptHashesByCrate = @{}
            $removedHashesByCrate = @{}
            $primaryFilesByCrateHash = @{}

            try {
                foreach ($file in [System.IO.Directory]::EnumerateFiles($depsDir)) {
                    if (Test-IsReparsePoint -Path $file) { continue }
                    $name = [System.IO.Path]::GetFileName($file)
                    if ($name -notmatch $depsArtifactPattern) { continue }
                    $crate = $Matches['crate']
                    $hash = $Matches['hash']
                    $ext = $Matches['ext']
                    $groupKey = "$crate|$ext"
                    $crateHashKey = "$crate|$hash"
                    try {
                        $fi = [System.IO.FileInfo]::new($file)
                        $entry = [pscustomobject]@{
                            Path      = $file
                            Name      = $name
                            Crate     = $crate
                            Hash      = $hash
                            Ext       = $ext
                            LastWrite = $fi.LastWriteTimeUtc
                        }
                        if (-not $groups.ContainsKey($groupKey)) {
                            $groups[$groupKey] = [System.Collections.Generic.List[object]]::new()
                        }
                        $groups[$groupKey].Add($entry)
                        if (-not $primaryFilesByCrateHash.ContainsKey($crateHashKey)) {
                            $primaryFilesByCrateHash[$crateHashKey] = [System.Collections.Generic.List[object]]::new()
                        }
                        $primaryFilesByCrateHash[$crateHashKey].Add($entry)
                    } catch {}
                }
            } catch {}

            foreach ($kvp in $groups.GetEnumerator()) {
                $entries = @($kvp.Value | Sort-Object @{ Expression = 'LastWrite'; Descending = $true }, @{ Expression = 'Name'; Descending = $true })
                if ($entries.Count -le 1) {
                    if ($entries.Count -eq 1) {
                        $keptHashesByCrate["$($entries[0].Crate)|$($entries[0].Hash)"] = $true
                    }
                    continue
                }
                # Always keep the newest entry in each group plus anything within MinTempAgeHours.
                $keptHashesByCrate["$($entries[0].Crate)|$($entries[0].Hash)"] = $true
                for ($i = 1; $i -lt $entries.Count; $i++) {
                    $e = $entries[$i]
                    $chKey = "$($e.Crate)|$($e.Hash)"
                    if ($e.LastWrite -ge $tempCutoffUtc) {
                        $keptHashesByCrate[$chKey] = $true
                        $script:ProtectedCount++
                        continue
                    }
                    $removedHashesByCrate[$chKey] = $e
                    $depFilesToDelete.Add([pscustomobject]@{
                        Path      = $e.Path
                        Subroot   = $depsDir
                        LastWrite = $e.LastWrite
                        Label     = 'Remove superseded Cargo deps artifact'
                    })
                }
            }

            # Sidecars (.d/.exp/.lib) sharing the exact crate+hash when no primary artifact for that hash is kept.
            foreach ($chKey in $removedHashesByCrate.Keys) {
                if ($keptHashesByCrate.ContainsKey($chKey)) { continue }
                $sample = $removedHashesByCrate[$chKey]
                $base = "$($sample.Crate)-$($sample.Hash)"
                foreach ($sideExt in $depsSidecarExtensions) {
                    $sidePath = Join-Path $depsDir ($base + $sideExt)
                    if ((Test-Path -LiteralPath $sidePath -PathType Leaf) -and -not (Test-IsReparsePoint -Path $sidePath)) {
                        try {
                            $sfi = [System.IO.FileInfo]::new($sidePath)
                            if ($sfi.LastWriteTimeUtc -lt $tempCutoffUtc) {
                                $depFilesToDelete.Add([pscustomobject]@{
                                    Path      = $sidePath
                                    Subroot   = $depsDir
                                    LastWrite = $sfi.LastWriteTimeUtc
                                    Label     = 'Remove superseded Cargo deps sidecar'
                                })
                            }
                        } catch {}
                    }
                }
            }
        }
    }

    foreach ($cand in ($depFilesToDelete | Sort-Object LastWrite, Path)) {
        $state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
        if (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes) {
            $stoppedEarly = $true
            break
        }
        $bytes = Remove-FileSafely -FilePath $cand.Path -AllowedSubroot $cand.Subroot -ActionLabel $cand.Label -RootFull $buildRootFull
        if ($bytes -gt 0 -or -not (Test-Path -LiteralPath $cand.Path)) {
            $stageBytes += $bytes
            $script:ReclaimedTotalBytes += $bytes
            $stageItems++
        }
    }
    Add-StageResult -StageName 'stage5_deps_dedup' -BytesReclaimed $stageBytes -ItemsRemoved $stageItems
}

# Stage 6: Age eviction (debug\examples\* then debug\deps\* older than MaxAgeDays; -Aggressive may remove debug\)
$state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
if ($stoppedEarly -or (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes)) {
    $stoppedEarly = $true
    Add-StageResult -StageName 'stage6_age_eviction' -BytesReclaimed 0 -ItemsRemoved 0 -SkippedBecauseWithinBudget $true
} else {
    $stageBytes = [int64]0
    $stageItems = 0

    foreach ($target in $cargoTargets) {
        if (Test-CargoTargetInUse -TargetDir $target -ProcessHints $processHints) {
            Write-Warning "Skipping in-use Cargo target for stage 6 eviction: $target"
            $script:SkippedCount++
            continue
        }
        foreach ($sub in @('examples', 'deps')) {
            $dir = Join-Path (Join-Path $target 'debug') $sub
            if (-not (Test-Path -LiteralPath $dir -PathType Container)) { continue }
            if (Test-HasReparseAncestorInRoot -Path $dir -StopAtRoot $buildRootFull) { continue }
            $oldFiles = [System.Collections.Generic.List[object]]::new()
            try {
                foreach ($file in [System.IO.Directory]::EnumerateFiles($dir)) {
                    if (Test-IsReparsePoint -Path $file) { continue }
                    try {
                        $fi = [System.IO.FileInfo]::new($file)
                        if ($fi.LastWriteTimeUtc -lt $ageCutoffUtc -and $fi.LastWriteTimeUtc -lt $tempCutoffUtc) {
                            $oldFiles.Add([pscustomobject]@{
                                Path      = $file
                                LastWrite = $fi.LastWriteTimeUtc
                            })
                        }
                    } catch {}
                }
            } catch {}

            foreach ($f in ($oldFiles | Sort-Object LastWrite, Path)) {
                $state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
                if (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes) {
                    $stoppedEarly = $true
                    break
                }
                $bytes = Remove-FileSafely -FilePath $f.Path -AllowedSubroot $dir -ActionLabel "Evict stale debug/$sub artifact" -RootFull $buildRootFull
                if ($bytes -gt 0 -or -not (Test-Path -LiteralPath $f.Path)) {
                    $stageBytes += $bytes
                    $script:ReclaimedTotalBytes += $bytes
                    $stageItems++
                }
            }
            if ($stoppedEarly) { break }
        }
        if ($stoppedEarly) { break }

        if ($Aggressive) {
            $state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
            if (-not (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes)) {
                $debugDir = Join-Path $target 'debug'
                if ((Test-Path -LiteralPath $debugDir -PathType Container) -and -not (Test-HasReparseAncestorInRoot -Path $debugDir -StopAtRoot $buildRootFull)) {
                    $bytes = Remove-DirectorySafely -DirPath $debugDir -AllowedSubroot $target -ActionLabel 'Aggressive remove unlocked debug target' -RootFull $buildRootFull
                    if ($bytes -gt 0 -or -not (Test-Path -LiteralPath $debugDir)) {
                        $stageBytes += $bytes
                        $script:ReclaimedTotalBytes += $bytes
                        $stageItems++
                    }
                }
            }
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
