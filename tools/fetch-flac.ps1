# SPDX-License-Identifier: GPL-3.0-or-later
# Fetches official Xiph FLAC 1.5.0 Win64 CLI binary and verifies its SHA-256 digest.

[CmdletBinding()]
param(
    [string]$InstallRoot = ""
)

$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest

Add-Type -AssemblyName System.IO.Compression.FileSystem

$FlacVersion = "1.5.0"
$FlacZipUrl = "https://github.com/xiph/flac/releases/download/$FlacVersion/flac-$FlacVersion-win.zip"
$ExpectedZipSha256 = "53f1500f0d6e7c61379d7fee50d4a9f7f504c650009506d9ba015530d76c0dde"
$ExpectedExeSha256 = "ff23d9cbc11d18c02f262c3ee455830ea13fbe8d9876249f0bdf101e3ad66709"

$RepoRoot = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot ".."))
if ([string]::IsNullOrWhiteSpace($InstallRoot)) {
    $InstallRoot = Join-Path $RepoRoot "target\tools\flac-$FlacVersion"
}

function Get-Sha256Hex([string]$FilePath) {
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try {
        $bytes = [System.IO.File]::ReadAllBytes($FilePath)
        return ([System.BitConverter]::ToString($sha.ComputeHash($bytes))).Replace("-", "").ToLowerInvariant()
    } finally {
        $sha.Dispose()
    }
}

$Win64Dir = Join-Path $InstallRoot "flac-$FlacVersion-win\Win64"
$FlacExe = Join-Path $Win64Dir "flac.exe"

$NeedsDownload = $true
if (Test-Path -LiteralPath $FlacExe) {
    $actualExeHash = Get-Sha256Hex $FlacExe
    if ($actualExeHash -eq $ExpectedExeSha256) {
        $NeedsDownload = $false
        Write-Host "Using cached flac $FlacVersion at $FlacExe (SHA256 verified)."
    }
}

if ($NeedsDownload) {
    $ToolsDir = Split-Path -Parent $InstallRoot
    if (-not (Test-Path -LiteralPath $ToolsDir)) {
        New-Item -ItemType Directory -Force -Path $ToolsDir | Out-Null
    }

    $ZipPath = Join-Path $ToolsDir "flac-$FlacVersion-win.zip"
    Write-Host "Downloading $FlacZipUrl ..."
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    Invoke-WebRequest -Uri $FlacZipUrl -OutFile $ZipPath -UseBasicParsing

    $actualZipHash = Get-Sha256Hex $ZipPath
    if ($actualZipHash -ne $ExpectedZipSha256) {
        Remove-Item -LiteralPath $ZipPath -Force -ErrorAction SilentlyContinue
        throw "SHA256 mismatch for ${ZipPath}: expected $ExpectedZipSha256, got $actualZipHash"
    }

    if (Test-Path -LiteralPath $InstallRoot) {
        Remove-Item -LiteralPath $InstallRoot -Recurse -Force
    }
    [System.IO.Compression.ZipFile]::ExtractToDirectory($ZipPath, $InstallRoot)

    if (-not (Test-Path -LiteralPath $FlacExe)) {
        throw "Expected binary not found after extraction: $FlacExe"
    }

    $actualExeHash = Get-Sha256Hex $FlacExe
    if ($actualExeHash -ne $ExpectedExeSha256) {
        throw "SHA256 mismatch for ${FlacExe}: expected $ExpectedExeSha256, got $actualExeHash"
    }
}

if (-not [string]::IsNullOrWhiteSpace($env:GITHUB_PATH)) {
    Add-Content -Path $env:GITHUB_PATH -Value $Win64Dir -Encoding UTF8
}

& $FlacExe --version
if ($LASTEXITCODE -ne 0) {
    throw "flac.exe --version failed with exit code $LASTEXITCODE"
}
