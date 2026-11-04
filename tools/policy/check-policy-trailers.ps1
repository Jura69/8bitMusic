# SPDX-License-Identifier: GPL-3.0-or-later
<#
.SYNOPSIS
  Every commit in <Base>..<Head> that touches a protected path must carry a Policy-Change
  trailer, so tightening or loosening a rule is always explicit in git history.

.DESCRIPTION
  CI job `policy` runs the copy of this script taken from <Base>, with the protected list also
  read from <Base> (fallback to <Head> only when <Base> predates the file). Merge commits are
  compared with their first parent. Accepted trailers:
    Policy-Change: tighten: <reason>
    Policy-Change: loosen: <reason>; approved-by: user YYYY-MM-DD
  The trailer is self-declared; whether it is honest stays a PM audit item.
#>
param(
    [string]$Base,
    [string]$Head = 'HEAD',
    [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'
$TrailerPattern = '^(tighten: \S.*|loosen: \S.*; approved-by: user \d{4}-\d{2}-\d{2})$'

function ConvertTo-GlobRegex([string]$glob) {
    $rx = [regex]::Escape($glob) -replace '\\\*\\\*/', '(.*/)?' -replace '\\\*\\\*', '.*' -replace '\\\*', '[^/]*' -replace '\\\?', '[^/]'
    return "^$rx$"
}

function Test-AnyGlob([string]$path, [string[]]$globs) {
    foreach ($g in $globs) { if ($path -match (ConvertTo-GlobRegex $g)) { return $true } }
    return $false
}

function Get-ProtectedRules([string]$repo, [string]$base, [string]$head) {
    $text = git -C $repo show "${base}:tools/policy/protected-paths.txt" 2>$null
    if ($LASTEXITCODE -ne 0 -or -not $text) { $text = git -C $repo show "${head}:tools/policy/protected-paths.txt" 2>$null }
    if (-not $text) { throw 'tools/policy/protected-paths.txt missing at base and head; refusing to fail open' }
    $lines = @($text | ForEach-Object { $_.Trim() } | Where-Object { $_ -and -not $_.StartsWith('#') })
    return @{
        Include = @($lines | Where-Object { -not $_.StartsWith('!') })
        Exclude = @($lines | Where-Object { $_.StartsWith('!') } | ForEach-Object { $_.Substring(1) })
    }
}

function Invoke-TrailerCheck([string]$repo, [string]$base, [string]$head) {
    $rules = Get-ProtectedRules $repo $base $head
    $problems = @()
    foreach ($c in @(git -C $repo rev-list "$base..$head")) {
        if (-not $c) { continue }
        $parents = @((git -C $repo rev-list --parents -n 1 $c) -split ' ' | Select-Object -Skip 1)
        $files = if ($parents.Count -gt 0) {
            @(git -C $repo diff --name-only --no-renames $parents[0] $c)
        } else {
            @(git -C $repo show --name-only --format= $c)
        }
        $touched = @($files | Where-Object { $_ -and (Test-AnyGlob $_ $rules.Include) -and -not (Test-AnyGlob $_ $rules.Exclude) })
        if ($touched.Count -eq 0) { continue }
        $trailers = @(git -C $repo log -1 --format='%(trailers:key=Policy-Change,valueonly)' $c | Where-Object { $_.Trim() })
        $valid = @($trailers | Where-Object { $_.Trim() -match $TrailerPattern })
        if ($valid.Count -eq 0) {
            $short = (git -C $repo log -1 --format='%h %s' $c)
            $problems += "$short touches protected $($touched -join ', ') without a valid 'Policy-Change: tighten: <reason>' or 'Policy-Change: loosen: <reason>; approved-by: user YYYY-MM-DD' trailer"
        }
    }
    return , $problems
}

function Invoke-SelfTest {
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ("trailer-selftest-" + [guid]::NewGuid())
    New-Item -ItemType Directory -Path $tmp | Out-Null
    try {
        git -C $tmp init -q -b main
        git -C $tmp config user.email selftest@example.invalid
        git -C $tmp config user.name selftest
        git -C $tmp config core.autocrlf false
        New-Item -ItemType Directory -Force -Path "$tmp/tools/policy" | Out-Null
        Set-Content "$tmp/tools/policy/protected-paths.txt" "Cargo.toml`nplans/**`n!plans/reports/**"
        Set-Content "$tmp/Cargo.toml" '[workspace]'
        git -C $tmp add -A; git -C $tmp commit -q -m base
        $base = (git -C $tmp rev-parse HEAD).Trim()
        $cases = @(
            @{ Name = 'protected change without trailer'; Want = 1; Msg = 'build: bump' },
            @{ Name = 'protected change with tighten trailer'; Want = 0; Msg = "build: add lint`n`nPolicy-Change: tighten: deny a lint" },
            @{ Name = 'loosen without user approval'; Want = 1; Msg = "build: drop lint`n`nPolicy-Change: loosen: allow a lint" }
        )
        $failed = 0
        foreach ($c in $cases) {
            git -C $tmp reset -q --hard $base
            Add-Content "$tmp/Cargo.toml" "# $($c.Name)"
            git -C $tmp commit -q -am $c.Msg
            $got = if ((Invoke-TrailerCheck $tmp $base 'HEAD').Count -gt 0) { 1 } else { 0 }
            $ok = $got -eq $c.Want
            if (-not $ok) { $failed++ }
            Write-Host ("[{0}] {1}: exit {2} (want {3})" -f ($(if ($ok) { 'ok' } else { 'FAIL' })), $c.Name, $got, $c.Want)
        }
        if ($failed -gt 0) { Write-Host "$failed self-test scenario(s) failed"; exit 1 }
        Write-Host 'check-policy-trailers self-test: 3/3 ok'
        exit 0
    } finally {
        Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
    }
}

if ($SelfTest) { Invoke-SelfTest }
if (-not $Base) { throw 'missing -Base <sha>' }
$repoRoot = (git rev-parse --show-toplevel).Trim()
$problems = Invoke-TrailerCheck $repoRoot $Base $Head
if ($problems.Count -gt 0) {
    Write-Host "Policy trailer check: RED ($($problems.Count) commit(s) in $Base..$Head)"
    $problems | ForEach-Object { Write-Host "  - $_" }
    exit 1
}
Write-Host "Policy trailer check: green ($Base..$Head)"
exit 0
