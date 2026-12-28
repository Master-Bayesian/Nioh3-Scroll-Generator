# Build an offline porting reference only after every scheduled replay passed.
[CmdletBinding()]
param([switch]$CheckCalibration)
. "$PSScriptRoot/Replay-Environment.ps1"

function Get-ResearchDigest([string]$Path) {
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

$expected = @(& "$PSScriptRoot/Invoke-CombatReplay.ps1" -ListSteps)
if ($expected.Count -ne 190 -or @($expected | Sort-Object -Unique).Count -ne 190) {
    throw "Review the replay schedule before certifying it"
}
$history = @(Get-Content -LiteralPath "$Replay/steps.jsonl" -Encoding utf8 | ConvertFrom-Json)
$latest = @{}
foreach ($record in $history) {
    if ($record.step -notin $expected) { throw "Unrecognized step $($record.step)" }
    $latest[$record.step] = $record
}
$completed = foreach ($case in $expected) {
    $result = $latest[$case]
    if (!$result -or $result.exitCode -ne 0) { throw "Missing successful replay of $case" }
    $source = if ($case.StartsWith("rust-")) { "Invoke-InventoryFixtures.ps1" } else { $case.Split(" ")[0]+".py" }
    $log = "$Replay/logs/$($case.Replace(' ','-')).log"
    if ((Get-ResearchDigest "$PSScriptRoot/$source") -ne $result.sourceSha256) { throw "Source drift in $case" }
    if ((Get-ResearchDigest $log) -ne $result.logSha256) { throw "Log drift in $case" }
    $result
}
$root = "$Replay/records"
$index = Get-Content -LiteralPath "$root/combat-evidence.json" -Raw -Encoding utf8 | ConvertFrom-Json -AsHashtable
if ($index.version -cne "PC 3.01.01" -or $index.native_receipts.Count -ne 174) {
    throw "Unexpected coverage"
}
foreach ($item in $index.native_receipts.GetEnumerator()) {
    $name = $item.Key
    if ($name -notmatch '^[a-zA-Z0-9_-]+$') { throw "Invalid receipt name" }
    $suffix = if ($name -in "contact-chain","unified","whole-contacts") { "" } else { "-native" }
    if ((Get-ResearchDigest "$root/$name$suffix.json") -ne $item.Value.sha256) { throw "Unbound receipt $name" }
}

$messages = [ordered]@{}
foreach ($module in "verify_harness","optimizer_vectors","public_evidence") {
    $log = "$Replay/logs/$module.log"
    & $VerifiedLauncher -Python $PY -MinimumFreeGiB 0 -ScriptPath "$PSScriptRoot/$module.py" *> $log
    if ($LASTEXITCODE -ne 0) {
        Get-Content -LiteralPath $log -Tail 18
        throw "Export failed at $module"
    }
    $msg = Get-Content -LiteralPath $log -Tail 1
    if ($msg -notlike "PASS *") { throw "Missing exporter result for $module" }
    $messages[$module]=$msg
    Write-Host $msg
}
$contract = Get-Content -LiteralPath "$root/optimizer-regression.json" -Raw -Encoding utf8 | ConvertFrom-Json -AsHashtable
if ($contract.exe_sha256 -ne (Get-ResearchDigest $env:NIOH3_PC30001_EXECUTABLE)) { throw "Game binding" }
if ($contract.inventory.selectors_sha256 -ne (Get-ResearchDigest "$root/optimizer-inputs.csv")) { throw "Input binding" }
if ($contract.inventory.answers_sha256 -ne (Get-ResearchDigest "$root/optimizer-answers.csv")) { throw "Answer binding" }
$messages.arithmetic = & "$PSScriptRoot/Test-ScoringReference.ps1" -Reference $root
$messages.comparator = & "$PSScriptRoot/Compare-Optimizer.ps1" -SelfTest -Reference $root
$messages.identity = & "$PSScriptRoot/Compare-Optimizer.ps1" -Actual "$root/optimizer-answers.csv" -Decisions "$root/optimizer-regression.json" -Reference $root
$matched = @()
if ($CheckCalibration) {
    $files = @("optimizer-inputs.csv","optimizer-answers.csv","optimizer-regression.json")
    foreach ($name in $contract.rows_sha256.Keys) { $files += "$name.json" }
    foreach ($file in $files) {
        if ((Get-ResearchDigest (Join-Path $env:DLC2_REA_ARCHIVE "records/$file")) -ne (Get-ResearchDigest "$root/$file")) {
            throw "Different from the first pass at $file"
        }
        $matched += $file
    }
}
$sources = & "$PSScriptRoot/Get-ReplaySources.ps1"
if ($sources.checked_import_closures -ne 188 -or $sources.fixture_sha256.Count -ne 10) { throw "Source coverage" }
$previous = @($history | Where-Object { $_.exitCode -ne 0 } | Select-Object step,utc,exitCode,sourceSha256,logSha256)
$tools = [ordered]@{}
foreach ($file in (Get-ChildItem -LiteralPath $PSScriptRoot -File | Sort-Object Name)) {
    $tools[$file.Name] = Get-ResearchDigest $file.FullName
}
$summary = [ordered]@{
    scope = "Final successful attempt per scheduled step. Earlier failed attempts retained as metadata. Synthetic offline data only. The comparator test uses its own reference. No independent product claim."
    version = $index.version
    generated_utc = [DateTime]::UtcNow.ToString("o")
    game_sha256 = $contract.exe_sha256
    editor_revision = (git -C $WC rev-parse HEAD)
    launcher_sha256 = Get-ResearchDigest $VerifiedLauncher
    evidence_sha256 = Get-ResearchDigest "$root/combat-evidence.json"
    regression_sha256 = Get-ResearchDigest "$root/optimizer-regression.json"
    reference_sha256 = $contract.inventory.answers_sha256
    scheduled = $expected.Count
    passed = $completed.Count
    previous_failures = $previous
    seconds_successful_steps = [Math]::Round(($completed | Measure-Object -Property seconds -Sum).Sum,2)
    native_receipts = $index.native_receipts.Count
    calibration_byte_matches = $matched
    checks = $messages
    sources = $sources
    tools_sha256 = $tools
    steps = @($completed)
}
$summary | ConvertTo-Json -Depth 9 | Set-Content -LiteralPath "$root/replay-checks.json" -Encoding utf8NoBOM
Write-Output "PASS $($summary.passed) replay steps, $($summary.native_receipts) native receipts and $($matched.Count) calibration comparisons"
