# SPDX-License-Identifier: GPL-3.0-or-later
$ErrorActionPreference = "Stop"
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"

$RepoRoot = Split-Path -Parent $PSScriptRoot
& "$PSScriptRoot\fetch-flac.ps1"

$FlacExe = Join-Path $RepoRoot "target\tools\flac-1.5.0\flac-1.5.0-win\Win64\flac.exe"
$SrcDir = Join-Path $RepoRoot "target\fixtures\committed-src"
$OutDir = Join-Path $RepoRoot "fixtures\committed"
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

Push-Location $RepoRoot
try {
    cargo test -p bitmusic-test-fixtures --locked -- --ignored tests::regenerate_committed_wav_sources --exact
    if ($LASTEXITCODE -ne 0) { throw "Failed to generate source WAV files" }
} finally {
    Pop-Location
}

& $FlacExe --silent --lax --verify -8 --force -o (Join-Path $OutDir "flac_16_44100.flac") (Join-Path $SrcDir "flac_16_44100.wav")
& $FlacExe --silent --lax --verify -8 --force -o (Join-Path $OutDir "flac_24_96000.flac") (Join-Path $SrcDir "flac_24_96000.wav")

ffmpeg -y -hide_banner -loglevel error -fflags +bitexact -flags:a +bitexact -i (Join-Path $SrcDir "alac_16_44100.wav") -c:a alac (Join-Path $OutDir "alac_16_44100.m4a")
ffmpeg -y -hide_banner -loglevel error -fflags +bitexact -flags:a +bitexact -i (Join-Path $SrcDir "alac_24_96000.wav") -c:a alac -compression_level 0 (Join-Path $OutDir "alac_24_96000.m4a")
ffmpeg -y -hide_banner -loglevel error -fflags +bitexact -flags:a +bitexact -i (Join-Path $SrcDir "mp3_lame_44100.wav") -c:a libmp3lame -b:a 128k (Join-Path $OutDir "mp3_lame_44100.mp3")
ffmpeg -y -hide_banner -loglevel error -fflags +bitexact -flags:a +bitexact -i (Join-Path $SrcDir "aac_lc_44100.wav") -c:a aac -b:a 128k (Join-Path $OutDir "aac_lc_44100.m4a")

$Sha256 = [System.Security.Cryptography.SHA256]::Create()
$Files = @(
    "flac_16_44100.flac",
    "flac_24_96000.flac",
    "alac_16_44100.m4a",
    "alac_24_96000.m4a",
    "mp3_lame_44100.mp3",
    "aac_lc_44100.m4a"
)

foreach ($Name in $Files) {
    $FilePath = Join-Path $OutDir $Name
    $Item = Get-Item $FilePath
    if ($Item.Length -ge 204800) {
        throw "Committed fixture $Name exceeds 200 KB ($($Item.Length) bytes)"
    }
    $Bytes = [System.IO.File]::ReadAllBytes($FilePath)
    $Hash = [System.BitConverter]::ToString($Sha256.ComputeHash($Bytes)).Replace("-", "").ToLowerInvariant()
    [System.IO.File]::WriteAllText("$FilePath.sha256", "$Hash  $Name`n")
    Write-Host "Generated $Name ($($Item.Length) bytes) sha256=$Hash"
}
