param(
    [Parameter(Mandatory)][int]$ProcessId,
    [Parameter(Mandatory)][int]$LauncherProcessId,
    [Parameter(Mandatory)][string]$Target,
    [Parameter(Mandatory)][string]$Staged,
    [Parameter(Mandatory)][string]$FileHash,
    [Parameter(Mandatory)][string]$PreviousHash,
    [Parameter(Mandatory)][string]$ManifestHash,
    [Parameter(Mandatory)][string]$Profile,
    [switch]$UseDefaultProfile
)
$ErrorActionPreference = 'Stop'
function Get-FileDigest([string]$Path) {
    $stream = [IO.File]::OpenRead($Path)
    $algorithm = [Security.Cryptography.SHA256]::Create()
    try { return [BitConverter]::ToString($algorithm.ComputeHash($stream)).Replace('-','').ToLowerInvariant() }
    finally { $stream.Dispose(); $algorithm.Dispose() }
}
function Assert-RegularFile([string]$Path) {
    # Windows PowerShell's FileSystem provider rejects canonical \\?\ paths.
    # System.IO preserves them, including long paths, without provider parsing.
    $attributes = [IO.File]::GetAttributes($Path)
    if (($attributes -band [IO.FileAttributes]::Directory) -or ($attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Update requires a regular executable file'
    }
}
function Write-Receipt($Value) {
    [IO.File]::WriteAllText((Join-Path $PSScriptRoot 'last-update-result.json'), ($Value | ConvertTo-Json))
}
function Wait-ForApplicationExit([int]$WaitId) {
    if ($WaitId -le 0 -or $WaitId -eq $PID) { throw 'Invalid update process identifier' }
    $process = Get-Process -Id $WaitId -ErrorAction SilentlyContinue
    if ($null -eq $process) { return }
    try {
        $exited = $process.WaitForExit(90000)
    } catch {
        # Opening the wait handle can race an already completed exit.
        if (Get-Process -Id $WaitId -ErrorAction SilentlyContinue) { throw }
        return
    } finally {
        $process.Dispose()
    }
    if (-not $exited) { throw 'Application did not exit safely' }
}
$failurePhase = 'validate-and-stage'
trap {
    $failure = $_.Exception.Message
    if ($prepared -and [IO.File]::Exists($prepared)) {
        # This is one exact sibling file created by this invocation, never a directory.
        if ([IO.Path]::GetDirectoryName($prepared) -eq $parent -and
            [IO.Path]::GetFileName($prepared) -match ('^' + [regex]::Escape([IO.Path]::GetFileName($targetPath)) + '\.update-[a-f0-9]{32}$')) {
            [IO.File]::Delete($prepared)
        }
    }
    Write-Receipt @{ status='failed'; mode='onefile'; failurePhase=$failurePhase; error=$failure; time=[DateTime]::UtcNow.ToString('o') }
    exit 1
}
$targetPath = [IO.Path]::GetFullPath($Target)
$stagePath = [IO.Path]::GetFullPath($Staged)
$parent = [IO.Path]::GetDirectoryName($targetPath)
if (-not $parent -or $targetPath -eq $stagePath -or [IO.Path]::GetExtension($targetPath) -ne '.exe') { throw 'Invalid one-file update target' }
foreach ($digest in @($FileHash, $PreviousHash, $ManifestHash)) {
    if ($digest -notmatch '^[a-fA-F0-9]{64}$') { throw 'Invalid update digest' }
}
Assert-RegularFile $targetPath
Assert-RegularFile $stagePath
if ((Get-FileDigest $targetPath) -ne $PreviousHash -or (Get-FileDigest $stagePath) -ne $FileHash) { throw 'Executable changed before update' }
$prepared = [IO.Path]::Combine($parent, ([IO.Path]::GetFileName($targetPath) + '.update-' + [guid]::NewGuid().ToString('N')))
$previous = [IO.Path]::Combine($parent, ([IO.Path]::GetFileName($targetPath) + '.previous-' + [guid]::NewGuid().ToString('N')))
[IO.File]::Copy($stagePath, $prepared, $false)
if ((Get-FileDigest $prepared) -ne $FileHash) { throw 'Replacement verification failed' }
$failurePhase = 'wait-for-exit'
foreach ($waitId in @($ProcessId, $LauncherProcessId) | Select-Object -Unique) {
    Wait-ForApplicationExit $waitId
}
$failurePhase = 'replace-executable'
Assert-RegularFile $targetPath
if ((Get-FileDigest $targetPath) -ne $PreviousHash) { throw 'Original executable changed while waiting' }
Assert-RegularFile $prepared
if ((Get-FileDigest $prepared) -ne $FileHash) { throw 'Replacement changed while waiting' }
$moved = $false
try {
    [IO.File]::Move($targetPath, $previous)
    $moved = $true
    [IO.File]::Move($prepared, $targetPath)
    $profileMode = if ($UseDefaultProfile) { 'system' } else { 'isolated' }
    Write-Receipt @{ status='awaiting-startup'; profileMode=$profileMode; mode='onefile'; target=$targetPath; previous=$previous;
        fileHash=$FileHash.ToLowerInvariant(); previousHash=$PreviousHash.ToLowerInvariant();
        manifestHash=$ManifestHash.ToLowerInvariant(); time=[DateTime]::UtcNow.ToString('o') }
    # The replacement launcher supplies fresh context to its child.
    foreach ($name in @('NIOH3_ONEFILE_EXE','NIOH3_ONEFILE_PID','NIOH3_ONEFILE_PAYLOAD_SHA256')) {
        [Environment]::SetEnvironmentVariable($name, $null, 'Process')
    }
    $start = New-Object System.Diagnostics.ProcessStartInfo
    $start.FileName = $targetPath
    # The launcher establishes its own runtime directory. Do not inherit a
    # potentially long outer-download directory as the Windows process CWD.
    $start.WorkingDirectory = $PSScriptRoot
    if (-not $UseDefaultProfile) {
        # Double terminal backslashes before the closing Windows argv quote.
        $quotedProfile = '"' + ([IO.Path]::GetFullPath($Profile) -replace '(\\+)$', '$1$1') + '"'
        $start.Arguments = '--user-data-dir ' + $quotedProfile
    }
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.WindowStyle = [Diagnostics.ProcessWindowStyle]::Hidden
    $failurePhase = 'start-replacement'
    $started = [Diagnostics.Process]::Start($start)
    $started.Dispose()
} catch {
    if ($moved) {
        if ([IO.File]::Exists($targetPath)) { [IO.File]::Delete($targetPath) }
        [IO.File]::Move($previous, $targetPath)
    }
    throw
}
# The verified replacement acknowledges startup before deleting the rollback copy.
