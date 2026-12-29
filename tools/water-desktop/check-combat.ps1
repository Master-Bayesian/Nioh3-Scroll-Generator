param(
    [Parameter(Mandatory)][string]$ReceiptDirectory,
    [Parameter(Mandatory)][string]$Java,
    [Parameter(Mandatory)][string]$Jar
)
$ErrorActionPreference = 'Stop'
$null = New-Item -Type Directory $ReceiptDirectory -Force
$root = (Resolve-Path -LiteralPath $ReceiptDirectory).Path
$spec = Get-Content -Raw -LiteralPath "$PSScriptRoot/CombatCompare.cfg"
$cases = [ordered]@{none=''; late='NoStale'; skip='NoUnverified'; overclaim='NoOverclaim'; yin='FrozenSlots'; route='SameObjective'; repeat='DistinctIncoming'; proof='NoMissingProof'; weapon='AttackingHand'; overload='LoadCapLegal'; cancel_show='NoCancelShow'}
$rows = foreach ($pair in $cases.GetEnumerator()) {
    $case = $pair.Key
    $folder = Join-Path $root $case
    $null = New-Item -Type Directory $folder -Force
    Copy-Item -LiteralPath "$PSScriptRoot/CombatCompare.tla" -Destination $folder
    [IO.File]::WriteAllText("$folder/CombatCompare.cfg", $spec.Replace('"none"', '"' + $case + '"'))
    Push-Location $folder
    try {
        & $Java -XX:+UseParallelGC -cp $Jar tlc2.TLC -workers 1 -config CombatCompare.cfg CombatCompare.tla *> tlc.log
        $status = $LASTEXITCODE
        $body = Get-Content -Raw -LiteralPath tlc.log
        $counts = [regex]::Match($body,'([0-9]+) distinct states found')
        $pass = if (!$pair.Value) {
            $status -eq 0 -and $body.Contains('No error has been found')
        } else {
            $status -eq 12 -and $body.Contains("Invariant $($pair.Value) is violated")
        }
        if (!$pass -or !$counts.Success) {Get-Content tlc.log -Tail 22; throw "Unexpected result in $case"}
        [pscustomobject]@{case=$case; invariant=$pair.Value; exit=$status; states=[int]$counts.Groups[1].Value}
    } finally { Pop-Location }
}
$rows | ConvertTo-Json | Set-Content -LiteralPath "$root/verification.json" -Encoding utf8
$rows
