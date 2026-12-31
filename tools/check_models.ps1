#Requires -Version 7
# Check the real models and require named counterexamples from each declared faulty variant.
param(
    [string]$Evidence = $env:NIOH3_QUALITY_EVIDENCE,
    [string]$Java = 'java',
    [string[]]$Model = @(),
    [int]$MaxParallel = 0
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
# Upstream rebuilds the v1.8.0 asset in place, which removes the pinned ID.
# v1.7.4 is final: this official asset is unchanged since 2024-08-08 (2,274,532 bytes).
$asset = 'https://api.github.com/repos/tlaplus/tlaplus/releases/assets/184694200?download=1'
$sha256 = '936A262061C914694DFD669A543BE24573C45D5AA0FF20A8B96B23D01E050E88'
$root = if ($env:NIOH3_BUILD_ROOT) { $env:NIOH3_BUILD_ROOT } elseif ($env:RUNNER_TEMP) { Join-Path $env:RUNNER_TEMP 'nioh3-quality' } else { 'D:/Nioh3_v080_deliverables' }
$cache = Join-Path $root 'tools/tla'
if (-not $Evidence) { $Evidence = Join-Path $root 'deliverables/quality-controls' }
New-Item -ItemType Directory -Force $cache,$Evidence | Out-Null
$jar = Join-Path $cache "tla2tools-$sha256.jar"
if (-not (Test-Path -LiteralPath $jar)) {
    $download = "$jar.$([Guid]::NewGuid().ToString('N')).download"
    try {
        $headers = @{
            Accept = 'application/octet-stream'
            'X-GitHub-Api-Version' = '2022-11-28'
        }
        # Hosted runners share the anonymous API limit of their address. The
        # token is dropped on the redirect to the asset storage.
        if ($env:GITHUB_TOKEN) { $headers.Authorization = "Bearer $env:GITHUB_TOKEN" }
        Invoke-WebRequest -Uri $asset -Headers $headers -MaximumRetryCount 3 -RetryIntervalSec 10 -OutFile $download
        if ((Get-FileHash -LiteralPath $download -Algorithm SHA256).Hash -ne $sha256) {
            throw 'Downloaded tla2tools.jar does not match the pinned digest'
        }
        Move-Item -LiteralPath $download -Destination $jar -Force
    } finally {
        if (Test-Path -LiteralPath $download) { Remove-Item -LiteralPath $download }
    }
}
if ((Get-FileHash -LiteralPath $jar -Algorithm SHA256).Hash -ne $sha256) { throw 'tla2tools.jar does not match the pinned digest' }
$run = Join-Path $cache ('check-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $run | Out-Null

$specs = @(Get-ChildItem (Join-Path $PSScriptRoot '../spec') -Recurse -Filter *.tla | Sort-Object FullName)
foreach ($name in $Model) {
    if ($name -notin $specs.BaseName) { throw "Unknown model: $name" }
}

# Build and validate the complete case list serially so missing files or bad
# control overrides fail closed before spawning any JVM.
$jobs = [System.Collections.Generic.List[object]]::new()
$index = 0
foreach ($spec in $specs | Where-Object { $Model.Count -eq 0 -or $_.BaseName -in $Model }) {
    $configuration = Get-Content -LiteralPath (Join-Path $spec.DirectoryName ($spec.BaseName + '.cfg')) -Raw
    $jobs.Add([pscustomobject]@{
        Index        = $index++
        SpecFullName = $spec.FullName
        SpecName     = $spec.Name
        SpecBaseName = $spec.BaseName
        Name         = 'correct'
        Config       = $configuration
        Expected     = ''
    })
    $controls = Join-Path $spec.DirectoryName ($spec.BaseName + '.negative.json')
    if (-not (Test-Path -LiteralPath $controls)) { throw "Model has no declared negative control: $($spec.FullName)" }
    foreach ($control in @(Get-Content -LiteralPath $controls -Raw | ConvertFrom-Json)) {
        $faulty = $configuration
        foreach ($property in $control.overrides.PSObject.Properties) {
            $pattern = '(?m)(\b' + [regex]::Escape($property.Name) + '\s*=\s*)(TRUE|FALSE)\b'
            if (-not [regex]::IsMatch($faulty,$pattern)) { throw "Control override missing: $($property.Name) in $($spec.Name)" }
            $replacement = if ($property.Value) { 'TRUE' } else { 'FALSE' }
            $faulty = [regex]::Replace($faulty,$pattern,('`${1}' + $replacement).Replace('`',''))
        }
        $jobs.Add([pscustomobject]@{
            Index        = $index++
            SpecFullName = $spec.FullName
            SpecName     = $spec.Name
            SpecBaseName = $spec.BaseName
            Name         = [string]$control.name
            Config       = $faulty
            Expected     = [string]$control.expected
        })
    }
}

$throttle = if ($MaxParallel -gt 0) {
    $MaxParallel
} else {
    [Math]::Min(4, [Math]::Max(1, [Environment]::ProcessorCount))
}

# Each case runs in an isolated working directory and metadir via
# ProcessStartInfo.WorkingDirectory (never Set-Location inside parallel
# runspaces, because Windows process CWD is process-wide).
$rawResults = @($jobs | ForEach-Object -Parallel {
    $job = $_
    $directory = Join-Path $using:run ($job.SpecBaseName + '-' + $job.Name)
    New-Item -ItemType Directory -Path $directory | Out-Null
    Copy-Item -LiteralPath $job.SpecFullName -Destination (Join-Path $directory $job.SpecName)
    $configPath = Join-Path $directory ($job.SpecBaseName + '.cfg')
    [IO.File]::WriteAllText($configPath, $job.Config)

    $psi = [System.Diagnostics.ProcessStartInfo]::new()
    $psi.FileName = $using:Java
    $psi.WorkingDirectory = $directory
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    foreach ($arg in @(
        '-XX:+UseParallelGC',
        '-Xmx1536m',
        # TLC 1.7.4 unpacks its standard modules here; parallel cases must not share them.
        ('-Djava.io.tmpdir=' + $directory),
        '-cp', $using:jar,
        'tlc2.TLC',
        '-metadir', (Join-Path $directory 'states'),
        '-cleanup',
        '-config', $configPath,
        $job.SpecName
    )) {
        [void]$psi.ArgumentList.Add($arg)
    }

    $process = [System.Diagnostics.Process]::new()
    $process.StartInfo = $psi
    [void]$process.Start()
    $stdoutTask = $process.StandardOutput.ReadToEndAsync()
    $stderrTask = $process.StandardError.ReadToEndAsync()
    $process.WaitForExit()
    $stdout = $stdoutTask.GetAwaiter().GetResult()
    $stderr = $stderrTask.GetAwaiter().GetResult()
    $code = $process.ExitCode
    $process.Dispose()

    $text = if ($stderr) { ($stdout + "`n" + $stderr).TrimEnd("`r", "`n") } else { $stdout.TrimEnd("`r", "`n") }
    $log = Join-Path $using:Evidence ($job.SpecBaseName + '-' + $job.Name + '.log')
    [IO.File]::WriteAllText($log, $text + "`n")
    $pass = if ($job.Expected) {
        $code -eq 12 -and [regex]::IsMatch($text, '(?m)^Error: ' + [regex]::Escape($job.Expected) + '\.?\s*$')
    } else {
        $code -eq 0 -and $text.Contains('No error has been found.', [StringComparison]::Ordinal)
    }
    $savedConfig = Join-Path $using:Evidence ($job.SpecBaseName + '-' + $job.Name + '.cfg')
    Copy-Item -LiteralPath $configPath -Destination $savedConfig
    [pscustomobject]@{
        Index         = $job.Index
        model         = $job.SpecBaseName
        case          = $job.Name
        expected      = $job.Expected
        exitCode      = $code
        pass          = $pass
        log           = $log
        configuration = $savedConfig
    }
} -ThrottleLimit $throttle)

$ordered = @($rawResults | Sort-Object Index)
$results = [System.Collections.Generic.List[object]]::new($ordered.Count)
foreach ($item in $ordered) {
    "{0}/{1}: pass={2}, exit={3}{4}" -f $item.model,$item.case,$item.pass,$item.exitCode,$(if($item.expected){"; required $($item.expected)"}else{''})
    $results.Add([pscustomobject]@{
        model         = $item.model
        case          = $item.case
        expected      = $item.expected
        exitCode      = $item.exitCode
        pass          = $item.pass
        log           = $item.log
        configuration = $item.configuration
    })
}
$results | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $Evidence 'model-controls.json')
if ($results.pass -contains $false) { exit 1 }
exit 0
