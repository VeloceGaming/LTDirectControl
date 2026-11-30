# Install a verified, packaged build into the game's mods folder.
# -PreviousVersion: the build currently installed; its files are checked first (omit only for a first install).
# -GameRoot: the game folder (default: $env:TFM2_GAME_DIR, else Steam's default path).
param([Parameter(Mandatory=$true)][string]$Version, [string]$PreviousVersion, [string]$GameRoot, [switch]$AllowRunningWithModUnloaded)
$ErrorActionPreference = 'Stop'
$taskGameProcesses = @(Get-Process -Name TeamfightManager2 -ErrorAction SilentlyContinue)
if ($taskGameProcesses.Count -ne 0) {
    if (-not $AllowRunningWithModUnloaded) { throw 'Close the game before installing.' }
    foreach ($taskGameProcess in $taskGameProcesses) {
        $taskModules = @($taskGameProcess.Modules)
        if ($taskModules.Count -eq 0) { throw 'Cannot verify that the running game has unloaded the mod.' }
        if (@($taskModules | Where-Object { $_.ModuleName -ieq 'lt_direct_control.dll' -or $_.ModuleName -ieq 'lt_direct_control_probe.dll' }).Count -ne 0) {
            throw 'The mod DLL is loaded; close the game before installing.'
        }
    }
    Write-Output 'Running game checked: the mod DLL is not loaded. Restart the game after installation.'
}
$taskRoot = Split-Path -Parent $PSScriptRoot
$packageRoot = Join-Path $taskRoot 'dist\lt_direct_control'
$gameRoot = if ($GameRoot) { $GameRoot } elseif ($env:TFM2_GAME_DIR) { $env:TFM2_GAME_DIR } else { 'C:\Program Files (x86)\Steam\steamapps\common\Teamfight Manager2' }
$installRoot = Join-Path $gameRoot 'mods\lt_direct_control'
# Builds before 1.0 used the mod ID lt_direct_control_probe. Its folder is
# checked like any previous install, then removed after a successful
# install so the game never loads both. (Its ui\imported folder is only a
# cache rebuilt from the user's emote folder.)
$legacyRoot = Join-Path $gameRoot 'mods\lt_direct_control_probe'
$legacy = (Test-Path -LiteralPath (Join-Path $legacyRoot 'lt_direct_control_probe.dll')) -and -not (Test-Path -LiteralPath (Join-Path $installRoot 'lt_direct_control.dll'))
$oldRoot = if ($legacy) { $legacyRoot } else { $installRoot }
$oldDll = if ($legacy) { 'lt_direct_control_probe.dll' } else { 'lt_direct_control.dll' }
$newRecord = Get-Content -LiteralPath (Join-Path $taskRoot "dist\build-$Version.json") -Raw | ConvertFrom-Json
$oldRecord = if ($PreviousVersion) { Get-Content -LiteralPath (Join-Path $taskRoot "dist\build-$PreviousVersion.json") -Raw | ConvertFrom-Json } else { $null }
if (-not $oldRecord -and (Test-Path -LiteralPath (Join-Path $oldRoot $oldDll))) { throw 'A build is already installed: pass -PreviousVersion so its files are checked before replacing them.' }
if ($newRecord.version -ne $Version) { throw 'Version mismatch.' }
function Assert-Hash([string]$Path, [string]$Expected) {
    if ((Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant() -ne $Expected) { throw "Fingerprint mismatch: $Path" }
}
# The installed game must be one the build was verified for (a build may
# carry tables for several game versions: supported_games in its record).
$gameHash = (Get-FileHash -LiteralPath (Join-Path $gameRoot 'TeamfightManager2.exe') -Algorithm SHA256).Hash.ToLowerInvariant()
$supportedGames = @($newRecord.executable_sha256)
if ($newRecord.supported_games) { $supportedGames += @($newRecord.supported_games.PSObject.Properties | ForEach-Object { $_.Value }) }
if ($supportedGames -notcontains $gameHash) { throw 'The installed game is not a version this build was verified for.' }
foreach ($entry in @(@('lt_direct_control.dll','dll_sha256'),@('mod.mod_info','metadata_sha256'))) {
    Assert-Hash (Join-Path $packageRoot $entry[0]) $newRecord.($entry[1])
    if ($oldRecord) {
        $installed = if ($entry[0] -eq 'lt_direct_control.dll') { $oldDll } else { $entry[0] }
        Assert-Hash (Join-Path $oldRoot $installed) $oldRecord.($entry[1])
    }
}
$graphics = Get-Content -LiteralPath (Join-Path $taskRoot 'tools\records\ui-graphics.json') -Raw | ConvertFrom-Json
foreach ($entry in $graphics.files.PSObject.Properties) {
    $source = Join-Path $packageRoot $entry.Name
    Assert-Hash $source $entry.Value
    $destination = [IO.Path]::GetFullPath((Join-Path $installRoot $entry.Name))
    if (-not $destination.StartsWith($installRoot + '\', [StringComparison]::OrdinalIgnoreCase)) { throw 'Asset destination escapes the mod folder.' }
}
New-Item -ItemType Directory -Path (Join-Path $installRoot 'ui') -Force | Out-Null
foreach ($entry in $graphics.files.PSObject.Properties) {
    New-Item -ItemType Directory -Path (Split-Path -Parent (Join-Path $installRoot $entry.Name)) -Force | Out-Null
    Copy-Item -LiteralPath (Join-Path $packageRoot $entry.Name) -Destination (Join-Path $installRoot $entry.Name) -Force
}
Copy-Item -LiteralPath (Join-Path $packageRoot 'lt_direct_control.dll') -Destination (Join-Path $installRoot 'lt_direct_control.dll') -Force
Copy-Item -LiteralPath (Join-Path $packageRoot 'mod.mod_info') -Destination (Join-Path $installRoot 'mod.mod_info') -Force
Assert-Hash (Join-Path $installRoot 'lt_direct_control.dll') $newRecord.dll_sha256
Assert-Hash (Join-Path $installRoot 'mod.mod_info') $newRecord.metadata_sha256
foreach ($entry in $graphics.files.PSObject.Properties) { Assert-Hash (Join-Path $installRoot $entry.Name) $entry.Value }
# Files left by earlier builds (1.7.12): anything in the mod folder that this
# build does not install is moved to dist\removed-from-install\<time>\ and
# listed. Kept: the Workshop uploader's two files and ui\imported (the mod's
# cache of the user's own emotes).
$expected = @{}
foreach ($entry in $graphics.files.PSObject.Properties) { $expected[$entry.Name.Replace('/', '\').ToLowerInvariant()] = $true }
foreach ($name in @('lt_direct_control.dll', 'mod.mod_info', 'mod.workshop_id', 'preview.jpg')) { $expected[$name] = $true }
$stale = @(Get-ChildItem -LiteralPath $installRoot -Recurse -File | Where-Object {
    $relative = $_.FullName.Substring($installRoot.Length + 1).ToLowerInvariant()
    -not $expected.ContainsKey($relative) -and -not $relative.StartsWith('ui\imported\')
})
if ($stale.Count -ne 0) {
    $removedRoot = Join-Path $taskRoot ('dist\removed-from-install\' + (Get-Date -Format 'yyyyMMdd-HHmmss'))
    foreach ($file in $stale) {
        $relative = $file.FullName.Substring($installRoot.Length + 1)
        $backup = Join-Path $removedRoot $relative
        New-Item -ItemType Directory -Path (Split-Path -Parent $backup) -Force | Out-Null
        Copy-Item -LiteralPath $file.FullName -Destination $backup
        Assert-Hash $backup (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        Remove-Item -LiteralPath $file.FullName -Force
        Write-Output "Removed old file $relative"
    }
    Write-Output "Removed $($stale.Count) files earlier builds left; copies in $removedRoot"
}
if ($legacy) {
    Remove-Item -LiteralPath $legacyRoot -Recurse -Force
    Write-Output "Removed the pre-1.0 install folder $legacyRoot (mod ID lt_direct_control_probe)."
}
$assetCount = @($graphics.files.PSObject.Properties).Count
Write-Output "Installed verified $Version DLL, metadata, and $assetCount UI assets; all fingerprints match."
