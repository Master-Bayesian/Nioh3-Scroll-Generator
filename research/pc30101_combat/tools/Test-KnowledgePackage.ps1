# Local integrity and contract checks. This script needs only the delivered files and PowerShell 7.
[CmdletBinding()]
param([string]$LocalPackage)
$ErrorActionPreference='Stop'
if ($PSVersionTable.PSVersion.Major -lt 7) { throw "Use PowerShell 7" }
if (!$LocalPackage) {
    $fixtureRoot=Join-Path $PSScriptRoot '../../../test_fixtures/pc30101_combat'
    $guide=Join-Path $PSScriptRoot '../../../docs/knowledge/versions/pc-v3.01.01'
    $contract=Get-Content -LiteralPath "$fixtureRoot/optimizer-regression.json" -Raw -Encoding utf8 | ConvertFrom-Json -AsHashtable
    $evidence=Get-Content -LiteralPath "$guide/combat-evidence.json" -Raw -Encoding utf8 | ConvertFrom-Json -AsHashtable
    if ($contract.version -cne 'PC 3.01.01' -or $evidence.version -cne $contract.version -or
        $contract.exe_sha256 -ne $evidence.build.executable_sha256 -or $evidence.native_receipts.Count -ne 174 -or
        $contract.rows_sha256.Count -ne 12 -or $contract.entry_controls.gate_cases.Count -ne 30) { throw 'Coverage mismatch' }
    foreach ($file in $contract.rows_sha256.GetEnumerator()) {
        if ($file.Key -cnotmatch '^[a-z0-9-]+$' -or (Get-FileHash -LiteralPath "$fixtureRoot/$($file.Key).json").Hash -ne $file.Value) {
            throw "Reference data drift in $($file.Key)"
        }
    }
    if ((Get-FileHash -LiteralPath "$fixtureRoot/optimizer-inputs.csv").Hash -ne $contract.inventory.selectors_sha256) { throw 'Input digest' }
    if ((Get-FileHash -LiteralPath "$fixtureRoot/optimizer-regression.json").Hash -ne $evidence.public_reference.contract_sha256) { throw 'Contract digest' }
    & "$PSScriptRoot/Test-ScoringReference.ps1" -Reference $fixtureRoot
    & "$PSScriptRoot/Compare-Optimizer.ps1" -Reference $fixtureRoot -SelfTest
    & "$PSScriptRoot/Compare-Optimizer.ps1" -Reference $fixtureRoot -Actual "$fixtureRoot/optimizer-answers.csv" -Decisions "$fixtureRoot/optimizer-regression.json"
    Write-Output "PASS version and reference data. No live game or independent product scorer was exercised."
    return
}
$root=(Resolve-Path -LiteralPath $LocalPackage).Path
$records=Join-Path $root 'records'
function Get-Digest([string]$File) {
    (Get-FileHash -LiteralPath $File -Algorithm SHA256).Hash.ToLowerInvariant()
}
function Read-Contract([string]$File) {
    Get-Content -LiteralPath (Join-Path $records $File) -Raw -Encoding utf8 | ConvertFrom-Json -AsHashtable
}
$manifest=@{}
foreach ($line in Get-Content -LiteralPath (Join-Path $root 'SHA256SUMS.txt') -Encoding utf8) {
    if ($line -cnotmatch '^([0-9a-f]{64})  ([A-Za-z0-9_./-]+)$') { throw 'Malformed checksum row' }
    $digest=$Matches[1]
    $rel=$Matches[2]
    if ($rel.Contains('..') -or $rel.StartsWith('/') -or $manifest.ContainsKey($rel)) { throw "Duplicate or invalid $rel" }
    if ((Get-Digest (Join-Path $root $rel)) -cne $digest) { throw "Changed $rel" }
    $manifest[$rel]=$digest
}
$receipt=Read-Contract 'replay-checks.json'
$vectors=Read-Contract 'optimizer-regression.json'
$index=Read-Contract 'combat-evidence.json'
$imports=Read-Contract 'local-dependencies.json'
if ($receipt.scheduled -ne 190 -or $receipt.passed -ne 190 -or $receipt.steps.Count -ne 190 -or
    @($receipt.steps.step|Sort-Object -Unique).Count -ne 190 -or $imports.entries.Count -ne 188 -or
    @($receipt.steps|Where-Object {$_.exitCode -ne 0}).Count -ne 0) { throw "Replay coverage" }
if ($receipt.game_sha256 -ne $vectors.exe_sha256 -or $receipt.version -cne 'PC 3.01.01' -or
    $index.version -cne $receipt.version -or $vectors.version -cne $receipt.version) { throw "Version" }
if ($receipt.evidence_sha256 -ne $manifest['records/combat-evidence.json'] -or
    $receipt.evidence_sha256 -ne $manifest['knowledge/combat-evidence.json'] -or
    $receipt.regression_sha256 -ne $manifest['records/optimizer-regression.json'] -or
    $receipt.sources.python_dependencies_sha256 -ne $manifest['records/local-dependencies.json'] -or
    $vectors.inventory.selectors_sha256 -ne $manifest['records/optimizer-inputs.csv'] -or
    $vectors.inventory.answers_sha256 -ne $manifest['records/optimizer-answers.csv']) { throw "Receipt identity" }
if ($index.native_receipts.Count -ne 174 -or $vectors.entry_controls.gate_cases.Count -ne 30 -or
    $vectors.entry_controls.assignments.valid -ne 736 -or $vectors.entry_controls.assignments.invalid -ne 3) {
    throw "Function coverage"
}
foreach ($entry in $receipt.tools_sha256.GetEnumerator()) {
    if ($manifest["tools/$($entry.Key)"] -ne $entry.Value) { throw "Tool mismatch $($entry.Key)" }
}
foreach ($entry in $imports.sha256.GetEnumerator()) {
    if ($manifest["tools/$($entry.Key).py"] -ne $entry.Value) { throw "Local dependency mismatch $($entry.Key)" }
}
foreach ($entry in $receipt.sources.fixture_sha256.GetEnumerator()) {
    if ($manifest["tools/$($entry.Key)"] -ne $entry.Value) { throw "Inventory generator mismatch $($entry.Key)" }
}
foreach ($step in $receipt.steps) {
    $file=if ($step.step.StartsWith("rust-")) { "Invoke-InventoryFixtures.ps1" } else { $step.step.Split(' ')[0]+'.py' }
    if ($manifest["tools/$file"] -ne $step.sourceSha256) { throw "Entry mismatch $file" }
}
foreach ($entry in $index.native_receipts.GetEnumerator()) {
    $key=$entry.Key
    $suffix=if ($key -in 'contact-chain','unified','whole-contacts') { '' } else { '-native' }
    if ($manifest["records/$key$suffix.json"] -ne $entry.Value.sha256) { throw "Native receipt mismatch $key" }
}
foreach ($entry in $vectors.rows_sha256.GetEnumerator()) {
    if ($manifest["records/$($entry.Key).json"] -ne $entry.Value) { throw "Regression source mismatch $($entry.Key)" }
}
$bound=0
foreach ($group in $index.Values) {
    if ($group -isnot [Collections.IDictionary] -or $group['row_sha256'] -isnot [Collections.IDictionary]) { continue }
    foreach ($entry in $group['row_sha256'].GetEnumerator()) {
        if ($manifest["records/$($entry.Key).json"] -ne $entry.Value) { throw "Evidence row mismatch $($entry.Key)" }
        $bound++
    }
}
if ($bound -ne 51) { throw "Unexpected row digest coverage $bound" }
& "$PSScriptRoot/Test-ScoringReference.ps1" -Reference $records
& "$PSScriptRoot/Compare-Optimizer.ps1" -Reference $records -SelfTest
& "$PSScriptRoot/Compare-Optimizer.ps1" -Reference $records -Actual "$records/optimizer-answers.csv" -Decisions "$records/optimizer-regression.json"
Write-Output "PASS $($manifest.Count) manifest files, 190 latest successful steps and 174 linked receipts. Reference check only."
