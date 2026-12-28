# Strict, row-order-independent comparison of a normalized candidate scorer export.
[CmdletBinding(DefaultParameterSetName="Compare")]
param(
    [Parameter(Mandatory,ParameterSetName="Compare")]
    [string]$Actual,
    [Parameter(ParameterSetName="Compare")]
    [string]$Decisions,
    [Parameter(Mandatory,ParameterSetName="SelfTest")]
    [switch]$SelfTest,
    [string]$Reference = (Join-Path $PSScriptRoot "../../../test_fixtures/pc30101_combat")
)
$ErrorActionPreference = "Stop"
if ($PSVersionTable.PSVersion.Major -lt 7) { throw "PowerShell 7 is required." }
$contract=Get-Content -LiteralPath (Join-Path $Reference 'optimizer-regression.json') -Raw -Encoding utf8 | ConvertFrom-Json
$table=Join-Path $Reference 'optimizer-answers.csv'
if ((Get-FileHash -LiteralPath $table).Hash -ne $contract.inventory.answers_sha256) { throw "Reference digest mismatch" }
$expected = @(Import-Csv -LiteralPath $table -Encoding utf8)
$fields = @($contract.inventory.lines)
if ($expected.Count -ne 384 -or $contract.inventory.rows -ne 384) { throw "Incomplete reference" }
function Get-CaseKey {
    param($Row)
    return "$($Row.allocation)/$($Row.mask)/$($Row.pair)"
}
$targets=@{}
foreach($entry in $expected) {
    $key=Get-CaseKey $entry
    if ($targets.ContainsKey($key)) { throw "Duplicate reference $key" }
    $targets[$key]=$entry
}
function Compare-CandidateResults {
    param([object[]]$Rows)
    $seen = @{}
    foreach ($row in $Rows) {
        $header=@($row.PSObject.Properties.Name)
        if (($header -join ',') -cne ($fields -join ',')) { return 'schema' }
        $key=Get-CaseKey $row
        if (!$targets.ContainsKey($key)) { return "unexpected $key" }
        if ($seen.ContainsKey($key)) { return "duplicate $key" }
        $seen[$key]=$true
        $goal=$targets[$key]
        foreach ($name in $fields) {
            if (![string]::Equals([string]$row.$name, [string]$goal.$name, [StringComparison]::Ordinal)) {
                if ($name -in 'damage','control_damage') {
                    $want=$goal.$name.Split(" ")
                    $got=([string]$row.$name).Split(" ")
                    for ($i=0; $i -lt [Math]::Min($want.Length,$got.Length); $i++) {
                        if ($want[$i] -cne $got[$i]) {
                            return ("case $key $name contact {0} expected {1} got {2}" -f ($i+1),$want[$i],$got[$i])
                        }
                    }
                }
                return "case $key $name expected $($goal.$name) got $($row.$name)"
            }
        }
    }
    if ($seen.Count -ne $targets.Count) {
        $missing = $targets.Keys | Where-Object { !$seen.ContainsKey($_) } | Sort-Object | Select-Object -First 1
        return "missing $missing"
    }
    return "matched"
}

# Normalized scores are keyed by physical choice. Ties are sets of physical choices.
function Get-DecisionKey {
    param($Row)
    if ($Row.column -cin 'first','total' -and $null -ne $Row.min_defense -and $null -eq $Row.weights) {
        return "$($Row.column)/$(ConvertTo-Json -InputObject $Row.min_defense -Compress)"
    }
    if ($Row.column -ceq 'katana_weighted' -and $Row.weights -is [array] -and $null -eq $Row.min_defense) {
        return "$($Row.column)/$(ConvertTo-Json -InputObject $Row.weights -Compress)"
    }
    return 'invalid'
}
function Compare-DecisionResults {
    param($Rows)
    $wanted=@{}
    foreach ($row in $contract.decisions) {
        $key=Get-DecisionKey $row
        if ($wanted.ContainsKey($key) -or $key -eq "invalid") { throw "Invalid reference decision $key" }
        $wanted[$key]=$row
    }
    if ($wanted.Count -ne 17 -or $Rows -isnot [array] -or $Rows.Count -ne 17) { return "decision count" }
    $seen=@{}
    foreach ($row in $Rows) {
        $key=Get-DecisionKey $row
        if (!$wanted.ContainsKey($key)) { return "unexpected query $key" }
        if ($seen.ContainsKey($key)) { return "duplicate query $key" }
        $seen[$key]=$true
        $goal=$wanted[$key]
        foreach ($f in 'eligible','best') {
            if ($row.PSObject.Properties.Name -cnotcontains $f -or
                (ConvertTo-Json -InputObject $row.$f -Compress) -cne (ConvertTo-Json -InputObject $goal.$f -Compress)) {
                return "decision $key $f"
            }
        }
        if ($row.ties -isnot [array] -or $row.ties.Count -ne $goal.ties.Count) { return "decision $key ties" }
        $given=foreach ($tie in $row.ties) { ConvertTo-Json -InputObject $tie -Compress }
        $correct=foreach ($tie in $goal.ties) { ConvertTo-Json -InputObject $tie -Compress }
        if ((($given|Sort-Object) -join '|') -cne (($correct|Sort-Object) -join '|')) { return "decision $key ties" }
    }
    return 'matched'
}
function Read-ScoreRows([string]$Path) {
    $full=(Resolve-Path -LiteralPath $Path).Path
    $csv=[Microsoft.VisualBasic.FileIO.TextFieldParser]::new($full,[Text.Encoding]::UTF8)
    try {
        $csv.SetDelimiters(',')
        $csv.TrimWhiteSpace=$false
        $csv.HasFieldsEnclosedInQuotes=$true
        $header=$csv.ReadFields()
        if ($header.Length -ne $fields.Count -or ($header -join ',') -cne ($fields -join ',')) { throw 'CSV schema' }
        while (!$csv.EndOfData) {
            $parts=$csv.ReadFields()
            if ($parts.Length -ne $fields.Count) { throw "Wrong field count near line $($csv.LineNumber)" }
            $row=[ordered]@{}
            for($i=0;$i -lt $parts.Length;$i++) { $row[$fields[$i]]=$parts[$i] }
            [pscustomobject]$row
        }
    } finally { $csv.Dispose() }
}

if (!$SelfTest) {
    $status=Compare-CandidateResults @(Read-ScoreRows $Actual)
    if ($status -cne 'matched') { throw $status }
    if (!$Decisions) {
        Write-Output "PASS 384 score rows only. Selection, ties and infeasibility were not compared."
        return
    }
    $payload=Get-Content -LiteralPath $Decisions -Raw -Encoding utf8 | ConvertFrom-Json
    $status=Compare-DecisionResults $payload.decisions
    if ($status -cne 'matched') { throw $status }
    Write-Output "PASS 384 normalized rows and 17 decisions including ties and the empty feasible set."
    return
}
$copy=$expected.Clone()
[array]::Reverse($copy)
if ((Compare-CandidateResults $copy) -cne 'matched') { throw "Order dependence" }
if ((Compare-CandidateResults $expected[1..383]) -notlike 'missing *') { throw "Missed missing row" }
$copy=$expected.Clone()
$copy[0]=$copy[1]
if ((Compare-CandidateResults $copy) -notlike 'duplicate *') { throw "Missed duplicate identity" }
foreach($field in @('projection','total','damage','control_damage','strong')) {
    $copy=$expected.Clone()
    $copy[0]=$expected[0].PSObject.Copy()
    if ($field -in 'damage','control_damage') {
        $hits=$copy[0].$field.Split(" ")
        $hits[1]=([int]$hits[1]+1).ToString()
        $copy[0].$field=$hits -join " "
    } elseif ($field -eq "projection") {
        $copy[0].projection=$expected[1].projection
    } else {
        $copy[0].$field=([int]$copy[0].$field+1).ToString()
    }
    $result=Compare-CandidateResults $copy
    if ($result -notlike "case 0/0/0 $field *") { throw "Missed $field ($result)" }
    if ($field -in 'damage','control_damage' -and $result -notlike '*contact 2 *') { throw "Wrong event index" }
}
$copy=$contract.decisions.Clone()
[array]::Reverse($copy)
if ((Compare-DecisionResults $copy) -cne 'matched') { throw 'Query ordering changed identity' }
$copy[0]=$copy[0].PSObject.Copy()
$copy[0].ties=$copy[0].ties.Clone()
[array]::Reverse($copy[0].ties)
if ((Compare-DecisionResults $copy) -cne 'matched') { throw 'Tie ordering changed identity' }
$encoded=ConvertTo-Json -InputObject $contract.decisions -Depth 8 -Compress
foreach ($fault in 'tie','empty','eligible','score','duplicate','weights') {
    $copy=ConvertFrom-Json -InputObject $encoded -NoEnumerate
    switch ($fault) {
        'tie' { $copy[0].ties=$copy[0].ties[0..0]; $expect='decision first/0 ties' }
        'empty' { $copy[10].ties=$copy[0].ties; $expect='decision total/4711 ties' }
        'eligible' { $copy[3].eligible++; $expect='decision total/4700 eligible' }
        'score' { $copy[1].best++; $expect='decision total/4672 best' }
        'duplicate' { $copy[2]=$copy[1]; $expect='duplicate query total/4672' }
        'weights' { $copy[11].weights[0]++; $expect='unexpected query katana_weighted/[101,0,0]' }
    }
    $result=Compare-DecisionResults $copy
    if ($result -cne $expect) { throw "Missed $fault, expected '$expect', got '$result'" }
}
Write-Output "PASS reordered scores, queries and ties, seven score faults and six decision faults."
