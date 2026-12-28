# Independent arithmetic check using PowerShell only. No emulator or project dependency.
[CmdletBinding()]
param([string]$Reference=(Join-Path $PSScriptRoot '../../../test_fixtures/pc30101_combat'))
$ErrorActionPreference='Stop'
if ($PSVersionTable.PSVersion.Major -lt 7) { throw "Use PowerShell 7" }
function Read-ScoreRecord([string]$Name) {
    Get-Content -LiteralPath (Join-Path $Reference ($Name+'.json')) -Raw -Encoding utf8 | ConvertFrom-Json -AsHashtable
}
$contract=Read-ScoreRecord 'optimizer-regression'
$answers=@(Import-Csv -LiteralPath (Join-Path $Reference 'optimizer-answers.csv') -Encoding utf8)
$inputs=@(Import-Csv -LiteralPath (Join-Path $Reference 'optimizer-inputs.csv') -Encoding utf8)
$physical=@{}
foreach ($inputRow in $inputs) {
    $id="$($inputRow.allocation)/$($inputRow.mask)/$($inputRow.pair)"
    if ($physical.ContainsKey($id)) { throw "Repeated input $id" }
    $physical[$id]=$inputRow
}
if ($physical.Count -ne 384 -or $answers.Count -ne 384) { throw 'Expected 384 physical choices' }
$rows=@{}
$counts=@{main=0;control=0}
$yangPairs=@('17 18','17 19','18 17','18 19','19 17','19 18')
foreach ($row in $answers) {
    $key="$($row.allocation)/$($row.mask)/$($row.pair)"
    if ($rows.ContainsKey($key) -or !$physical.ContainsKey($key)) { throw "Bad join $key" }
    $record=$physical[$key]
    $mask=[int]$row.mask
    if ($mask -notin 0..31 -or [int]$row.pair -notin 0..5 -or [int]$row.allocation -notin 0..1) { throw $key }
    $armor=foreach($bit in 0..4){ 3+$bit+8*(($mask -shr $bit) -band 1) }
    $indices="0 1 2 $($armor -join ' ') 8 9 10 16 $($yangPairs[[int]$row.pair]) 20 21 22 23 24 25"
    if ($record.projection -cne $row.projection -or $indices -cne $record.bag_indices -or
        ($contract.inventory.profiles[[int]$row.allocation] -join ' ') -cne $record.attributes) { throw "Selection $key" }
    foreach ($roster in 'main','control') {
        $prefix=if ($roster -eq 'main') { '' } else { 'control_' }
        [long[]]$hits=$row.($prefix+'damage').Split(' ')
        $sum=0L
        $opening=0L
        for ($i=0;$i -lt $hits.Count;$i++) {
            if ($hits[$i] -lt 0) { throw "Negative loss in $key" }
            $sum+=$hits[$i]
            if ($i -lt 6) { $opening+=$hits[$i] }
        }
        if ($hits.Count -ne [int]$row.($prefix+'contacts') -or $hits[0] -ne [long]$row.($prefix+'first') -or
            $opening -ne [long]$row.($prefix+'six') -or $sum -ne [long]$row.($prefix+'total')) { throw "Score $key $roster" }
        $counts[$roster]+=$hits.Count
    }
    $rows[$key]=$row
}
if ($counts.main -ne 18768 -or $counts.control -ne 18768) { throw "Hit count" }

foreach ($case in $contract.decisions) {
    $best=$null
    $eligible=0
    $ties=[Collections.Generic.List[string]]::new()
    foreach ($entry in $rows.GetEnumerator()) {
        $row=$entry.Value
        if ($case.column -ne 'katana_weighted' -and [int]$row.defense -lt $case.min_defense) { continue }
        $eligible++
        $value=switch ($case.column) {
            'first' { [long]$row.first }
            'total' { [long]$row.total }
            'katana_weighted' {
                [long]$row.sword_ki*$case.weights[0]+[long]$row.quick*$case.weights[1]+[long]$row.strong*$case.weights[2]
            }
            default { throw "Unknown objective" }
        }
        if ($null -eq $best -or $value -gt $best) { $best=$value; $ties.Clear() }
        if ($value -eq $best) { $ties.Add($entry.Key) }
    }
    $oracle=foreach ($tie in $case.ties) { $tie -join '/' }
    if ($eligible -ne $case.eligible -or $best -ne $case.best -or
        (($oracle|Sort-Object) -join ' ') -cne (($ties|Sort-Object) -join ' ')) { throw "Decision $($case.column)" }
}

$routes=Read-ScoreRecord 'grace-routes'
$graceHitCount=0
if ($contract.decisions.Count -ne 17 -or $routes.rows.Count -ne 12 -or $contract.grace_controls.Count -ne 12) { throw 'Query count' }
foreach ($index in 0..11) {
    $case=$contract.grace_controls[$index]
    $totals=foreach ($run in $routes.rows[$index].runs) {
        $sum=0L
        foreach ($event in $run.steps) {
            $packet=$event[6]
            if ($packet[0]+$packet[1] -ne $packet[2]) { throw 'Damage channels' }
            $sum+=$packet[2]
            $graceHitCount++
        }
        $sum
    }
    $maximum=($totals|Measure-Object -Maximum).Maximum
    $winners=foreach($i in 0..2){ if ($totals[$i] -eq $maximum) { $i } }
    if (($totals -join ' ') -cne ($case.totals -join ' ') -or ($winners -join ' ') -cne ($case.ranking -join ' ')) {
        throw "Grace control $index"
    }
}
if ($graceHitCount -ne 612) { throw 'Grace contact count' }
Write-Output "PASS independent arithmetic for 384 choices, 37,536 Water Sword hits, 17 decisions and 12 Grace rankings over 612 hits."
