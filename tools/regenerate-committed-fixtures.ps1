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
    cargo test -p bitmusic-engine-core --test ogg_caf_codecs --locked -- --ignored regenerate_ogg_caf_wav_sources --exact
    if ($LASTEXITCODE -ne 0) { throw "Failed to generate OGG/CAF source WAV files" }
} finally {
    Pop-Location
}

& $FlacExe --silent --lax --verify -8 --force -o (Join-Path $OutDir "flac_16_44100.flac") (Join-Path $SrcDir "flac_16_44100.wav")
& $FlacExe --silent --lax --verify -8 --force -o (Join-Path $OutDir "flac_24_96000.flac") (Join-Path $SrcDir "flac_24_96000.wav")

ffmpeg -y -hide_banner -loglevel error -fflags +bitexact -flags:a +bitexact -i (Join-Path $SrcDir "alac_16_44100.wav") -c:a alac (Join-Path $OutDir "alac_16_44100.m4a")
ffmpeg -y -hide_banner -loglevel error -fflags +bitexact -flags:a +bitexact -i (Join-Path $SrcDir "alac_24_96000.wav") -c:a alac -compression_level 0 (Join-Path $OutDir "alac_24_96000.m4a")
ffmpeg -y -hide_banner -loglevel error -fflags +bitexact -flags:a +bitexact -i (Join-Path $SrcDir "mp3_lame_44100.wav") -c:a libmp3lame -b:a 128k (Join-Path $OutDir "mp3_lame_44100.mp3")
ffmpeg -y -hide_banner -loglevel error -fflags +bitexact -flags:a +bitexact -i (Join-Path $SrcDir "aac_lc_44100.wav") -c:a aac -b:a 128k (Join-Path $OutDir "aac_lc_44100.m4a")
# OGG: ffmpeg's Ogg muxer picks a random stream serial even with +bitexact, so the
# .ogg bytes (and their .sha256) change on every run; the decoded audio is identical.
# Tests only rely on the decoded audio. CAF output is byte-reproducible.
ffmpeg -y -hide_banner -loglevel error -fflags +bitexact -i (Join-Path $SrcDir "vorbis_44100.wav") -flags:a +bitexact -c:a libvorbis -b:a 96k (Join-Path $OutDir "vorbis_44100.ogg")
ffmpeg -y -hide_banner -loglevel error -fflags +bitexact -i (Join-Path $SrcDir "vorbis_44100.wav") -flags:a +bitexact -c:a libopus -b:a 64k (Join-Path $OutDir "opus_48000.ogg")
ffmpeg -y -hide_banner -loglevel error -fflags +bitexact -i (Join-Path $SrcDir "alac_16_44100_caf.wav") -flags:a +bitexact -c:a alac (Join-Path $OutDir "alac_16_44100.caf")
ffmpeg -y -hide_banner -loglevel error -fflags +bitexact -i (Join-Path $SrcDir "pcm24_48000.wav") -flags:a +bitexact -c:a pcm_s24le (Join-Path $OutDir "pcm24_48000.caf")

$Sha256 = [System.Security.Cryptography.SHA256]::Create()
$Files = @(
    "flac_16_44100.flac",
    "flac_24_96000.flac",
    "alac_16_44100.m4a",
    "alac_24_96000.m4a",
    "mp3_lame_44100.mp3",
    "aac_lc_44100.m4a",
    "vorbis_44100.ogg",
    "opus_48000.ogg",
    "alac_16_44100.caf",
    "pcm24_48000.caf"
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
