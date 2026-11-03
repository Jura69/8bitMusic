# SPDX-License-Identifier: GPL-3.0-or-later
# Verifies that a Git release tag (e.g. v0.1.0 or v0.1.0-rc.1) matches [workspace.package] version
# in Cargo.toml and that app/src-tauri/tauri.conf.json does not duplicate the version field.

[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$Tag,

    [string]$CargoTomlPath = "",

    [string]$TauriConfPath = ""
)

$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest

$RepoRoot = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot ".."))
if ([string]::IsNullOrWhiteSpace($CargoTomlPath)) {
    $CargoTomlPath = Join-Path $RepoRoot "Cargo.toml"
}
if ([string]::IsNullOrWhiteSpace($TauriConfPath)) {
    $TauriConfPath = Join-Path $RepoRoot "app\src-tauri\tauri.conf.json"
}

if (-not (Test-Path -LiteralPath $CargoTomlPath)) {
    [Console]::Error.WriteLine("ERROR: Cargo.toml not found at '$CargoTomlPath'.")
    exit 1
}

$cargoLines = Get-Content -LiteralPath $CargoTomlPath -Encoding UTF8
$inWorkspacePackage = $false
$workspaceVersion = $null

foreach ($line in $cargoLines) {
    $trimmed = $line.Trim()
    if ($trimmed -match '^\[(.+)\]$') {
        $section = $Matches[1].Trim()
        $inWorkspacePackage = ($section -eq "workspace.package")
        continue
    }
    if ($inWorkspacePackage -and $trimmed -match '^version\s*=\s*"([^"]+)"') {
        $workspaceVersion = $Matches[1]
        break
    }
}

if ([string]::IsNullOrWhiteSpace($workspaceVersion)) {
    [Console]::Error.WriteLine("ERROR: Could not find [workspace.package] version in '$CargoTomlPath'.")
    exit 1
}

if (Test-Path -LiteralPath $TauriConfPath) {
    $tauriJson = Get-Content -LiteralPath $TauriConfPath -Raw -Encoding UTF8 | ConvertFrom-Json
    $hasVersionProp = $null -ne $tauriJson.PSObject.Properties["version"]
    if ($hasVersionProp) {
        [Console]::Error.WriteLine("ERROR: '$TauriConfPath' must not define 'version'; Cargo.toml [workspace.package] is the single source of truth.")
        exit 1
    }
}

if ($Tag -notmatch '^v(?<base>\d+\.\d+\.\d+)(?:-(?<prerelease>[0-9A-Za-z.-]+))?$') {
    [Console]::Error.WriteLine("ERROR: Invalid release tag format '$Tag'. Expected 'v<MAJOR>.<MINOR>.<PATCH>' or 'v<MAJOR>.<MINOR>.<PATCH>-<PRERELEASE>'.")
    exit 1
}

$tagBaseVersion = $Matches["base"]
if ($tagBaseVersion -ne $workspaceVersion) {
    [Console]::Error.WriteLine("ERROR: Release tag '$Tag' (base version '$tagBaseVersion') does not match [workspace.package] version '$workspaceVersion' in Cargo.toml.")
    exit 1
}

Write-Host "Release tag '$Tag' matches [workspace.package] version '$workspaceVersion' (single source of truth verified)."
exit 0
