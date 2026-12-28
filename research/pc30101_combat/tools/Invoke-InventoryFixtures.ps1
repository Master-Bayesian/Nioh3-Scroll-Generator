# Read-only game and editor inputs. Writes are confined to the private fixture and replay roots.
[CmdletBinding()]
param(
    [ValidateSet("Generate","Owners","Lint")]
    [string]$Phase = "Generate",
    [string]$Only = ""
)
. "$PSScriptRoot/Replay-Environment.ps1"
$timer=[Diagnostics.Stopwatch]::StartNew()
function Confirm-Exit {
    param([int]$Code,[string]$Name)
    if ($Code -ne 0) { throw "$Name failed ($Code)" }
    Write-Host ("PASS {0} at {1:N2} s" -f $Name,$timer.Elapsed.TotalSeconds)
}
$tasks = @(
    [pscustomobject]@{Name="generation"; Package="pc3110-offline-candidates"; File="generation-proof.rs"}
    [pscustomobject]@{Name="weapon"; Package="pc3110-extra-weapons"; File="additional-weapons.rs"}
    [pscustomobject]@{Name="event"; Package="pc3110-event-equipment"; File="event-equipment.rs"}
    [pscustomobject]@{Name="spell"; Package="pc3110-spell-equipment"; File="spell-equipment.rs"}
    [pscustomobject]@{Name="ignition"; Package="pc3110-ignition-equipment"; File="ignition-equipment.rs"}
    [pscustomobject]@{Name="combat"; Package="pc3110-combat-equipment"; File="combat-equipment.rs"}
    [pscustomobject]@{Name="credit"; Package="pc3110-credit-equipment"; File="credit-equipment.rs"}
    [pscustomobject]@{Name="empire"; Package="pc3110-empire-equipment"; File="empire-equipment.rs"}
)
if ($Only -and $Only -notin $tasks.Name) { throw "No matching generator" }
if ($Phase -in "Generate","Lint") {
Set-Location -LiteralPath $WC
$env:TMP="$WORK\fixture-temp\test-temp"
$env:TEMP=$env:TMP
$env:DLC2_WC="$WC"
$env:NIOH3_PC30001_EXECUTABLE="$GS\Nioh3.exe"
$null=[IO.Directory]::CreateDirectory($env:TEMP)
$crate=(Join-Path $WC crates).Replace('\','/')
$materializer=Join-Path $WORK "roll-observer/crates/nioh3-protected"
$source=Join-Path $crate 'nioh3-protected'
$hash=(Get-FileHash -LiteralPath "$source/src/equipment_seeds.rs" -Algorithm SHA256).Hash
if($hash -ne 'E61FEC3D432E48E526E0430FCBBBE448BA48700BF6AF3B9EDD5A5F4DB42E7AE8'){throw "Equipment source drift"}
$null=[IO.Directory]::CreateDirectory("$WORK/roll-observer/packages/contracts")
foreach($file in (Get-ChildItem -LiteralPath "$source/src","$source/data" -File -Recurse)){
  $copy=Join-Path $materializer ([IO.Path]::GetRelativePath($source,$file.FullName))
  $null=[IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($copy))
  Copy-Item -LiteralPath $file.FullName -Destination $copy -Force
}
foreach($file in (Get-ChildItem -LiteralPath "$WC/packages/contracts" -File -Filter '*.json')){
  Copy-Item -LiteralPath $file.FullName -Destination (Join-Path "$WORK/roll-observer/packages/contracts" $file.Name) -Force
}
$null=[IO.Directory]::CreateDirectory("$WORK/roll-observer/apps/workshop")
Copy-Item -LiteralPath "$WC/apps/workshop/item-names.json" -Destination "$WORK/roll-observer/apps/workshop/item-names.json" -Force
$addon=[IO.File]::ReadAllText("$source/Cargo.toml").Replace('path = "../nioh3-',('path = "'+$crate+'/nioh3-'))
[IO.File]::WriteAllText("$materializer/Cargo.toml",$addon)
$rust=[IO.File]::ReadAllText("$materializer/src/equipment_seeds.rs")
$needle='        Ok((record, digest))'
if($rust.IndexOf($needle) -lt 0 -or $rust.IndexOf($needle) -ne $rust.LastIndexOf($needle)){throw "Ambiguous materializer"}
$observe=@'
        if self.state.type_class == 4 {
            let folder = std::path::PathBuf::from(std::env::var_os("DLC2_RESEARCH").ok_or_else(HostError::invalid_request)?).join("rolls");
            let item = u16::from_le_bytes([record[0],record[1]]);
            std::fs::write(folder.join(format!("{item:04x}-{seed}.bin")),record)
                .map_err(|_|HostError::invalid_request())?;
        }
        Ok((record, digest))
'@
[IO.File]::WriteAllText("$materializer/src/equipment_seeds.rs",$rust.Replace($needle,$observe))
$materializer=$materializer.Replace('\','/')
    foreach($task in $tasks) {
        if ($Only -and $task.Name -ne $Only) { continue }
        $base="$WORK/$($task.Name)-lab"
        $null=[IO.Directory]::CreateDirectory($base)
        $fileName=$task.File
        $packageName=$task.Package
$manifest=@"
[workspace]
[package]
name = "$packageName"
version = "0.1.0"
edition = "2021"
publish = false
[[bin]]
name = "$packageName"
path = "$fileName"
[dependencies]
nioh3-pc30001 = { path = "$crate/nioh3-pc30001" }
nioh3-worker = { path = "$crate/nioh3-worker" }
nioh3-protected = { path = "$materializer" }
serde_json = "1"
"@
[IO.File]::WriteAllText("$base/Cargo.toml",$manifest)
Copy-Item -LiteralPath "$KB/tools/$fileName" -Destination "$base/$fileName"
if (!(Test-Path "$base/Cargo.lock")) {Copy-Item -LiteralPath 'crates/nioh3-protected/Cargo.lock' -Destination "$base/Cargo.lock"}
[System.Diagnostics.Process]::GetCurrentProcess().PriorityClass="BelowNormal"
$env:CARGO_NET_OFFLINE='true'
$env:CARGO_PROFILE_DEV_OPT_LEVEL='2'
$env:CARGO_PROFILE_DEV_DEBUG='0'
        if ($Phase -eq "Generate") {
            cargo run --offline -q -j 3 --manifest-path "$base/Cargo.toml"
        } else {
            cargo clippy --offline -q -j 3 --no-deps --manifest-path "$base/Cargo.toml" -- -D warnings
        }
        Confirm-Exit $LASTEXITCODE $packageName
    }
}
if ($Phase -in "Owners","Lint") {
Set-Location -LiteralPath $WC
$base="$WORK\fixture-lab"
$env:TMP="$WORK\fixture-temp\test-temp"
$env:TEMP=$env:TMP
$env:NIOH3_PC30001_EXECUTABLE="$GS\Nioh3.exe"
$env:CARGO_NET_OFFLINE='true'
$crate=(Join-Path $WC crates).Replace('\','/')
$source=Join-Path $crate 'nioh3-save'
$fixture=Join-Path $base 'crates/nioh3-eligibility-fixture'
$null=[IO.Directory]::CreateDirectory($env:TEMP)
$null=[IO.Directory]::CreateDirectory($fixture)
$null=[IO.Directory]::CreateDirectory("$base/spec/save_commit")
Copy-Item -LiteralPath "$WC/spec/save_commit/SaveCommit.tla" -Destination "$base/spec/save_commit/SaveCommit.tla"
$hash=(Get-FileHash -LiteralPath "$source/src/loadout.rs" -Algorithm SHA256).Hash
if($hash -ne '0C3936A3D2359F22926272E58462044DC9F69C522647C16907B7F7D774745DEC'){throw "Fixture path has drifted"}
$ctest=(Get-FileHash -LiteralPath "$source/src/loadout/core_tests.rs" -Algorithm SHA256).Hash
if($ctest -ne '02F2D656437D4E2A570EC8269B11EB6DB3D95BBA26D5701A01F9F1254FF20685'){throw "Core fixture drift"}
foreach($file in (Get-ChildItem -LiteralPath "$source/src" -Recurse -File)) {
  $rel=[IO.Path]::GetRelativePath($source,$file.FullName)
  $target=Join-Path $fixture $rel
  $null=[IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($target))
  Copy-Item -LiteralPath $file.FullName -Destination $target -Force
}
$manifest=[IO.File]::ReadAllText("$source/Cargo.toml").Replace('name = "nioh3-save"','name = "nioh3-eligibility-fixture"').Replace('../nioh3-domain',"$crate/nioh3-domain")
$manifest+="`n[dev-dependencies]`nnioh3-pc30001 = { path = `"$crate/nioh3-pc30001`" }`n"
[IO.File]::WriteAllText("$fixture/Cargo.toml",$manifest)
if(!(Test-Path "$fixture/Cargo.lock")){Copy-Item -LiteralPath "$crate/nioh3-protected/Cargo.lock" -Destination "$fixture/Cargo.lock"}
Copy-Item -LiteralPath "$KB/tools/eleven-positions.rs" -Destination "$fixture/src/loadout/eligibility.rs" -Force
[IO.File]::AppendAllText("$fixture/src/loadout.rs","`n#[cfg(test)]`nmod eligibility;`n")
[System.Diagnostics.Process]::GetCurrentProcess().PriorityClass="BelowNormal"
Copy-Item -LiteralPath "$KB/tools/owned-inventory.rs" -Destination "$fixture/src/loadout/owned-inventory.rs" -Force
[IO.File]::AppendAllText("$fixture/src/loadout/core_tests.rs",'
include!("owned-inventory.rs");
')
$env:CARGO_PROFILE_TEST_OPT_LEVEL='2'
$env:CARGO_PROFILE_TEST_DEBUG='0'
    if ($Phase -eq "Owners") {
        foreach($target in "loadout::eligibility::verify_eleven_positions","loadout::core_tests::replay_owned_inventory") {
            $output=cargo test --offline -q -j 3 --manifest-path "$fixture/Cargo.toml" --lib $target -- --exact --nocapture
            $status=$LASTEXITCODE
            $output|Write-Output
            Confirm-Exit $status $target
            if (($output -join " ") -notmatch "1 passed; 0 failed") { throw "Missing fixture test $target" }
        }
    } else {
        cargo clippy --offline -q -j 3 --no-deps --manifest-path "$fixture/Cargo.toml" --tests
        Confirm-Exit $LASTEXITCODE "fixture lint"
    }
}
