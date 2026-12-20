[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$UpstreamRoot,
    [Parameter(Mandatory)][string]$BuildRoot,
    [Parameter(Mandatory)][string]$PythonExe,
    [string]$Version = 'dev'
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$package = Split-Path -Parent $PSScriptRoot
$pinned = (Get-Content -LiteralPath (Join-Path $package 'UPSTREAM.lock') -Raw).Trim()
$upstream = (Resolve-Path -LiteralPath $UpstreamRoot).Path
if ((git -C $upstream rev-parse HEAD).Trim() -ne $pinned) {
    throw "RenoDX HEAD must equal $pinned."
}
$modules = @('external/reshade', 'external/gtl', 'external/frozen', 'external/json', 'external/minhook', 'external/Streamline', 'external/Detours')
$reshade = Join-Path $upstream 'external/reshade'
$moduleStates = @(git -C $upstream submodule status -- @modules) + @(git -C $reshade submodule status -- deps/imgui)
if ($moduleStates.Count -ne $modules.Count + 1 -or ($moduleStates | Where-Object { !$_.StartsWith(' ') })) {
    throw 'Initialize all required submodules at their pinned commits.'
}
$sourceRoots = @($upstream) + @($modules | ForEach-Object { Join-Path $upstream $_ }) + @(Join-Path $reshade 'deps/imgui')
foreach ($root in $sourceRoots) {
    if (git -C $root status --porcelain --untracked-files=no --ignore-submodules=all) {
        throw "Expected clean tracked files in '$root'."
    }
}
if ($Version -notmatch '^[a-zA-Z0-9._-]+$') { throw 'Invalid build version.' }
$python = (Resolve-Path -LiteralPath $PythonExe).Path
$build = [IO.Path]::GetFullPath($BuildRoot)
if (Test-Path -LiteralPath $build) { throw 'Choose a new build directory.' }
New-Item -ItemType Directory -Path $build | Out-Null
$env:TEMP = $build
$env:TMP = $build

$vswhere = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Microsoft Visual Studio/Installer/vswhere.exe'
$vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (!$vs) { throw 'No x64 MSVC toolset was found by vswhere.' }
Import-Module (Join-Path $vs 'Common7/Tools/Microsoft.VisualStudio.DevShell.dll')
Enter-VsDevShell -VsInstallPath $vs -SkipAutomaticLocation -DevCmdArguments '-arch=x64 -host_arch=x64' | Out-Null
$cl = (Get-Command cl.exe -ErrorAction Stop).Source
$fxc = (Get-Command fxc.exe -ErrorAction Stop).Source
$dumpbin = (Get-Command dumpbin.exe -ErrorAction Stop).Source

$src = Join-Path $build 'src'
$game = Join-Path $src 'games/nioh3'
New-Item -ItemType Directory -Path $game -Force | Out-Null
foreach ($name in @('mods', 'shaders', 'utils', 'embed_file.cpp')) {
    Copy-Item -LiteralPath (Join-Path $upstream "src/$name") -Destination $src -Recurse
}
# Pinned embed_file.cpp uses std::vector through a transitive MSVC include.
# Force the standard declaration with /FI on all supported toolset revisions.
Copy-Item -Path (Join-Path $package 'src/*') -Destination $game
$embed = Join-Path $build 'embed'
New-Item -ItemType Directory -Path $embed | Out-Null
$preset = Get-Content -LiteralPath (Join-Path $package 'preset-1.json') -Raw
Set-Content -LiteralPath (Join-Path $embed 'studio_preset.h') -Encoding ascii -Value @"
inline constexpr char STUDIO_PRESET_ONE[] = R"preset($preset)preset";
"@

$embedTool = Join-Path $build 'embed_file.exe'
& $cl /nologo /std:c++latest /EHsc /MT /FIvector "/Fo:$build/embed_file.obj" "/Fe:$embedTool" (Join-Path $src 'embed_file.cpp')
& $python (Join-Path $package 'shaders.py') $game $embed $fxc $embedTool

$external = Join-Path $upstream 'external'
$includes = @('reshade', 'gtl/include', 'frozen/include', 'json/include', 'minhook/include', 'Streamline/include', 'Detours/src')
$includeArgs = foreach ($dependency in $includes) {
    $path = Join-Path $external $dependency
    if (!(Test-Path -LiteralPath $path)) { throw "Missing RenoDX submodule: $dependency" }
    "/I$path"
}
$out = Join-Path $build 'artifact'
New-Item -ItemType Directory -Path $out | Out-Null
$name = 'renodx-nioh3-sdr.addon64'
$addon = Join-Path $out $name
Push-Location -LiteralPath $build
try {
    & $cl /nologo /std:c++latest /utf-8 /bigobj /EHsc /MT /O2 /DWIN32=1 /DNOMINMAX /DNDEBUG /LD "/I$build" @includeArgs "/Fo:$build/addon.obj" (Join-Path $game 'addon.cpp') /link "/OUT:$addon" "/IMPLIB:$build/addon.lib" user32.lib dxgi.lib d3d12.lib d3d11.lib dxguid.lib shell32.lib ole32.lib advapi32.lib version.lib
    $exports = (& $dumpbin /exports $addon) -join [Environment]::NewLine
    foreach ($symbol in @('NAME', 'DESCRIPTION')) {
        if ($exports -notmatch "(?m)\s$symbol\s*$") { throw "Missing add-on export: $symbol" }
    }
} finally {
    Pop-Location
}
$sha = (Get-FileHash -LiteralPath $addon -Algorithm SHA256).Hash.ToLowerInvariant()
Set-Content -LiteralPath (Join-Path $out "$name.sha256") -Encoding ascii -Value "$sha *$name"
[ordered]@{
    version = $Version
    file = $name
    sha256 = $sha
    upstream_commit = $pinned
    studio_settings_version = 1
    preset_sha256 = (Get-FileHash -LiteralPath (Join-Path $package 'preset-1.json') -Algorithm SHA256).Hash.ToLowerInvariant()
} | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $out 'renodx-addon-manifest.json')
Write-Output "Verified $addon ($sha)"
