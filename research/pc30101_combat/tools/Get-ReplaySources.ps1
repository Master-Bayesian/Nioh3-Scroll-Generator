# Read-only source checks for the private lab and the original optimizer control.
[CmdletBinding()]
param()
. "$PSScriptRoot/Replay-Environment.ps1"
$ErrorActionPreference='Stop'
$dependencies = Get-Content -LiteralPath "$Replay/records/local-dependencies.json" -Raw | ConvertFrom-Json -AsHashtable
$inputSet = @("crates","spec/save_commit/SaveCommit.tla","apps/workshop/item-names.json","packages/contracts")
$state = @(git -C $WC status --short --untracked-files=all -- $inputSet)
if ($LASTEXITCODE -or $state.Count) { throw "Editor sources outside the recorded revision" }
$tree = @(git -C $WC ls-tree HEAD -- $inputSet)
if ($LASTEXITCODE -or $tree.Length -ne $inputSet.Count) { throw "Missing editor tree data" }
$mapping = [ordered]@{
    'generation-proof.rs' = 'generation'
    'additional-weapons.rs' = 'weapon'
    'event-equipment.rs' = 'event'
    'spell-equipment.rs' = 'spell'
    'ignition-equipment.rs' = 'ignition'
    'combat-equipment.rs' = 'combat'
    'credit-equipment.rs' = 'credit'
    'empire-equipment.rs' = 'empire'
    'eleven-positions.rs' = 'eligibility.rs'
    'owned-inventory.rs' = 'owned-inventory.rs'
}
$phases = @{}
foreach ($row in (Get-Content -LiteralPath "$Replay/steps.jsonl" | ConvertFrom-Json)) {
    if ($row.step -like "rust-*" -and $row.exitCode -eq 0) { $phases[$row.step]=([DateTimeOffset]$row.utc).UtcDateTime }
}
$rust=[ordered]@{}
$locks=[ordered]@{}
foreach ($file in $mapping.Keys) {
    $name=$mapping[$file]
    if ($name.EndsWith('.rs')) {
        $folder="$WORK/fixture-lab/crates/nioh3-eligibility-fixture"
        $copy="$folder/src/loadout/$name"
        $phase="rust-owners"
    } else {
        $folder="$WORK/$name-lab"
        $copy="$folder/$file"
        $phase="rust-generate"
    }
    $source=Get-Item -LiteralPath "$PSScriptRoot/$file"
    $hash=(Get-FileHash -LiteralPath $source.FullName).Hash
    if ($source.LastWriteTimeUtc -gt $phases[$phase] -or $hash -ne (Get-FileHash -LiteralPath $copy).Hash) {
        throw "Fixture source mismatch $file"
    }
    $rust[$file]=$hash
    $locks[(Split-Path $folder -Leaf)]=(Get-FileHash -LiteralPath "$folder/Cargo.lock").Hash
}
$history = [ordered]@{
    'crates/nioh3-runtime/src/combat_context/progression.rs' = '1a0364d4d98e9cc114bc057ae66b4e5c56af7e5b9fe341d0299f058a5df3a48d'
    'crates/nioh3-loadout/src/pipeline.rs' = '4fd3a5a39db7ffe77e0cd7a73247b9a459af8e5c48a2183719e897a44dc1ec46'
}
foreach ($name in $history.Keys) {
    if ((Get-FileHash -LiteralPath "$OP/$name").Hash -ne $history[$name]) { throw "Legacy comparison has changed at $name" }
}
$oldBoard=Join-Path $env:DLC2_REA_ARCHIVE "pc202-scoreboard.json"
$oldHash=(Get-FileHash -LiteralPath $oldBoard).Hash
if ($oldHash -ne 'F32DBE6A26CC010AC671E47D2CFDA8CF03FAB3441C8BBB8720870C934D179DE3') { throw "Historical evidence drift" }
$board=Get-Content -LiteralPath $oldBoard -Raw | ConvertFrom-Json -AsHashtable
$observations=[ordered]@{}
foreach ($pair in $board.witnesses.GetEnumerator()) { $observations[$pair.Key]=$pair.Value.status }
if ($board.pc_build -cne 'PC202' -or $board.summary.match -ne 3 -or $board.summary.mismatch -ne 0 -or
    @($observations.Values | Where-Object {$_ -eq "match"}).Count -ne 6) { throw "Historical control" }
[ordered]@{
    scope="Source copies at verification, plus local modification times compared to the start of each phase. The editor tree was checked at export. The historical scorer comparison uses working file hashes, including local changes."
    editor_tree=$tree
    powershell=$PSVersionTable.PSVersion.ToString()
    rustc=(rustc --version)
    cargo=(cargo --version)
    fixture_sha256=$rust
    lock_sha256=$locks
    python_dependencies_sha256=(Get-FileHash -LiteralPath "$Replay/records/local-dependencies.json").Hash
    checked_import_closures=$dependencies.entries.Count
    historical_files_sha256=$history
    historical_board=[ordered]@{
        scope="Earlier PC 2.02 only. Six observations across three distinct action keys. Pending observations are excluded."
        sha256=$oldHash
        build=$board.pc_build
        source=$board.source
        observations=$observations
        summary=$board.summary
    }
}
