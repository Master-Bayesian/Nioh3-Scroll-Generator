param(
    [string]$OutputPath = "bin\nioh3_seed_accelerator.dll",
    [string]$OutputDir
)

$ErrorActionPreference = "Stop"
$projectRoot = Split-Path -Parent $PSScriptRoot
$sourcePath = Join-Path $PSScriptRoot "native_seed_accelerator.cu"
if ($OutputDir) {
    $OutputPath = Join-Path $OutputDir ([System.IO.Path]::GetFileName($OutputPath))
}
$resolvedOutput = if ([System.IO.Path]::IsPathRooted($OutputPath)) { $OutputPath } else { Join-Path $projectRoot $OutputPath }
$buildRoot = if ($env:NIOH3_BUILD_ROOT) { $env:NIOH3_BUILD_ROOT } else { 'D:\Nioh3_v080_deliverables' }
$tempDirectory = if ($OutputDir) { $env:TEMP } else { Join-Path $buildRoot 'tmp/native-seed' }
New-Item -ItemType Directory -Path $tempDirectory -Force | Out-Null
$outputDirectory = Split-Path -Parent $resolvedOutput
New-Item -ItemType Directory -Path $outputDirectory -Force | Out-Null

$vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
if (-not (Test-Path -LiteralPath $vswhere)) {
    throw "Visual Studio Installer vswhere.exe was not found."
}
$visualStudio = & $vswhere -latest -products * -version '[17,18)' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $visualStudio) {
    throw "A Visual C++ x64 toolchain was not found."
}
$vcvars = Join-Path $visualStudio "VC\Auxiliary\Build\vcvars64.bat"
$nvcc = Join-Path $env:ProgramFiles "NVIDIA GPU Computing Toolkit\CUDA\v13.3\bin\nvcc.exe"
if (-not (Test-Path -LiteralPath $nvcc)) {
    throw "CUDA 13.3 nvcc.exe was not found."
}

$architectures = '-gencode=arch=compute_75,code=sm_75 -gencode=arch=compute_86,code=sm_86 -gencode=arch=compute_89,code=sm_89 -gencode=arch=compute_89,code=compute_89 -gencode=arch=compute_120,code=sm_120 -gencode=arch=compute_120,code=compute_120'
$sourceHash = (Get-FileHash -LiteralPath $sourcePath -Algorithm SHA256).Hash.ToLowerInvariant()
# Preserve the PC2 ABI-2 source identity. PC3 cache keys use the transitive list.
$buildId = "sha256:$sourceHash"
$sources = [ordered]@{}
foreach ($relative in @(
    'research/native_seed_accelerator.cu',
    'research/native_enemy_matcher.cuh',
    'research/native_pc3_search_abi.h',
    'research/native_pc3_search_host.inl',
    'research/native_pc3_search_device.inl'
)) {
    $sources[$relative] = (Get-FileHash -LiteralPath (Join-Path $projectRoot $relative) -Algorithm SHA256).Hash.ToLowerInvariant()
}
$sourceIdentity = [string]::Join("`n", @($sources.GetEnumerator() | ForEach-Object { $_.Key + ':' + $_.Value }))
$pc3BuildId = 'sha256:' + [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($sourceIdentity))).ToLowerInvariant()
$buildDefinition = '-DNIOH3_SEED_ACCELERATOR_BUILD_ID=\"{0}\"' -f $buildId
$command = 'call "{0}" 10.0.26100.0 -vcvars_ver=14.44.35207 >nul && "{1}" -std=c++17 -O3 -shared -Xptxas=-v {2} {3} -o "{4}" "{5}"' -f $vcvars, $nvcc, $architectures, $buildDefinition, $resolvedOutput, $sourcePath
Push-Location -LiteralPath $tempDirectory
$previousTemp = $env:TEMP
$previousTmp = $env:TMP
try {
    $env:TEMP = $tempDirectory
    $env:TMP = $tempDirectory
    & cmd.exe /d /s /c $command
} finally {
    $env:TEMP = $previousTemp
    $env:TMP = $previousTmp
    Pop-Location
}
if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $resolvedOutput)) {
    throw "The CUDA Seed accelerator build failed."
}

$dllHash = (Get-FileHash -LiteralPath $resolvedOutput -Algorithm SHA256).Hash.ToLowerInvariant()
$manifestPath = [System.IO.Path]::ChangeExtension($resolvedOutput, ".build.json")
$manifest = [ordered]@{
    schema = "nioh3-native-build/v1"
    component = "nioh3_seed_accelerator"
    abi_version = 2
    pc3_seed_search_abi = 3
    pc3_build_id = $pc3BuildId
    sources = $sources
    build_id = $buildId
    source = "research/native_seed_accelerator.cu"
    source_sha256 = $sourceHash
    binary = [System.IO.Path]::GetFileName($resolvedOutput)
    binary_sha256 = $dllHash
    compiler = (& $nvcc --version | Select-Object -Last 1).Trim()
    flags = "-std=c++17 -O3 -shared -Xptxas=-v $architectures"
}
$manifest | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $manifestPath -Encoding utf8

Get-Item -LiteralPath $resolvedOutput | Select-Object FullName, Length, LastWriteTime
Get-FileHash -LiteralPath $resolvedOutput -Algorithm SHA256
Get-Item -LiteralPath $manifestPath | Select-Object FullName, Length, LastWriteTime
