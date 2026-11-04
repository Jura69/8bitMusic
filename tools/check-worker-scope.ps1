# SPDX-License-Identifier: GPL-3.0-or-later
<#
.SYNOPSIS
  Worker scope gate: a worker's changes must stay inside the phase's ```inventory block and
  never touch a protected path.

.DESCRIPTION
  Always run the copy from the base ref, never the one in the tree being checked:
    git show "${Base}:tools/check-worker-scope.ps1" > $env:TEMP\scope.ps1
    pwsh -File $env:TEMP\scope.ps1 -Phase <phase.md> -Base <ref> [-Baseline <file>]
  Changes = `git diff --name-status --no-renames <Base>` (committed, staged and unstaged) plus
  untracked files, minus paths listed in -Baseline (snapshot taken when the worker was
  dispatched). The protected list is read from <Base> as well. Exit 1 on any violation.

.PARAMETER Phase
  Phase markdown file holding exactly one ```inventory block (one repo-root path or glob per
  line; `*` stays in a segment, `**` spans segments).
.PARAMETER Base
  Base ref; defaults to `git merge-base main HEAD`.
.PARAMETER Baseline
  File listing pre-existing untracked paths to ignore (one per line).
.PARAMETER SelfTest
  Runs the six built-in scenarios in a temporary git repository.
#>
param(
    [string]$Phase,
    [string]$Base,
    [string]$Baseline,
    [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'

function ConvertTo-GlobRegex([string]$glob) {
    $rx = [regex]::Escape($glob) -replace '\\\*\\\*/', '(.*/)?' -replace '\\\*\\\*', '.*' -replace '\\\*', '[^/]*' -replace '\\\?', '[^/]'
    return "^$rx$"
}

function Test-AnyGlob([string]$path, [string[]]$globs) {
    foreach ($g in $globs) { if ($path -match (ConvertTo-GlobRegex $g)) { return $true } }
    return $false
}

function Get-ProtectedRules([string]$repo, [string]$base) {
    $text = git -C $repo show "${base}:tools/policy/protected-paths.txt" 2>$null
    if ($LASTEXITCODE -ne 0 -or -not $text) { throw "protected-paths.txt missing at $base; refusing to fail open" }
    $lines = @($text | ForEach-Object { $_.Trim() } | Where-Object { $_ -and -not $_.StartsWith('#') })
    return @{
        Include = @($lines | Where-Object { -not $_.StartsWith('!') })
        Exclude = @($lines | Where-Object { $_.StartsWith('!') } | ForEach-Object { $_.Substring(1) })
    }
}

function Test-Protected([string]$path, $rules) {
    return (Test-AnyGlob $path $rules.Include) -and -not (Test-AnyGlob $path $rules.Exclude)
}

function Read-Inventory([string]$phaseFile) {
    $text = Get-Content -Raw -LiteralPath $phaseFile
    $blocks = [regex]::Matches($text, '(?ms)^```inventory\s*\r?\n(.*?)^```')
    if ($blocks.Count -ne 1) { throw "$phaseFile must contain exactly one ``````inventory block (found $($blocks.Count))" }
    $entries = @($blocks[0].Groups[1].Value -split '\r?\n' | ForEach-Object { $_.Trim() } | Where-Object { $_ })
    foreach ($e in $entries) {
        if ($e -notmatch '/' -or $e -match '\s') { throw "invalid inventory line '$e': use one full repo-root path or glob per line" }
    }
    return $entries
}

function Invoke-ScopeCheck([string]$repo, [string]$phaseFile, [string]$base, [string]$baselineFile) {
    $rules = Get-ProtectedRules $repo $base
    $inventory = Read-Inventory $phaseFile
    $baseline = @()
    if ($baselineFile -and (Test-Path -LiteralPath $baselineFile)) {
        $baseline = @(Get-Content -LiteralPath $baselineFile | ForEach-Object { $_.Trim() } | Where-Object { $_ })
    }
    $changes = [ordered]@{}
    foreach ($line in @(git -C $repo diff --name-status --no-renames $base)) {
        if ($line -match '^([A-Z])\d*\t(.+)$') { $changes[$Matches[2]] = $Matches[1] }
    }
    foreach ($u in @(git -C $repo ls-files --others --exclude-standard)) {
        if ($u -and $baseline -notcontains $u) { $changes[$u] = 'U' }
    }
    $problems = @()
    foreach ($path in $changes.Keys) {
        $status = $changes[$path]
        if (Test-Protected $path $rules) {
            $problems += "$path [$status]: protected path. Fix: revert it; only the PM changes it at the gate, with a Policy-Change trailer."
        } elseif (-not (Test-AnyGlob $path $inventory) -and -not (Test-AnyGlob $path @('plans/reports/**'))) {
            $what = if ($status -eq 'D') { 'deleted outside the inventory' } else { 'outside the phase inventory' }
            $problems += "$path [$status]: $what. Fix: revert it, or ask the PM to extend the ``````inventory block."
        }
    }
    return , $problems
}

function Invoke-SelfTest {
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ("scope-selftest-" + [guid]::NewGuid())
    New-Item -ItemType Directory -Path $tmp | Out-Null
    try {
        git -C $tmp init -q -b main
        git -C $tmp config user.email selftest@example.invalid
        git -C $tmp config user.name selftest
        git -C $tmp config core.autocrlf false
        New-Item -ItemType Directory -Force -Path "$tmp/tools/policy", "$tmp/src", "$tmp/crates/arch-guard" | Out-Null
        Set-Content "$tmp/tools/policy/protected-paths.txt" "Cargo.toml`ntools/**`ncrates/arch-guard/**"
        Set-Content "$tmp/phase.md" "# P`n``````inventory`nsrc/allowed.rs`nsrc/new_*.rs`n```````n"
        Set-Content "$tmp/Cargo.toml" '[workspace]'
        foreach ($f in 'src/allowed.rs', 'src/other.rs', 'crates/arch-guard/guard.rs') { Set-Content "$tmp/$f" '// x' }
        Set-Content "$tmp/.gitignore" 'phase.md'
        git -C $tmp add -A; git -C $tmp commit -q -m base
        $phase = "$tmp/phase.md"
        $cases = @(
            @{ Name = 'edit inside inventory'; Want = 0; Do = { Add-Content "$tmp/src/allowed.rs" '// y' } },
            @{ Name = 'edit outside inventory'; Want = 1; Do = { Add-Content "$tmp/src/other.rs" '// y' } },
            @{ Name = 'edit protected path'; Want = 1; Do = { Add-Content "$tmp/Cargo.toml" '# y' } },
            @{ Name = 'untracked file outside inventory'; Want = 1; Do = { Set-Content "$tmp/src/stray.rs" '// y' } },
            @{ Name = 'rename guard onto inventory file'; Want = 1; Do = {
                    git -C $tmp rm -q src/allowed.rs; git -C $tmp mv crates/arch-guard/guard.rs src/allowed.rs } },
            @{ Name = 'untracked file listed in baseline'; Want = 0; Baseline = 'src/stray.rs'; Do = { Set-Content "$tmp/src/stray.rs" '// y' } }
        )
        $failed = 0
        foreach ($c in $cases) {
            git -C $tmp reset -q --hard; git -C $tmp clean -qfd -e phase.md
            & $c.Do
            $bl = $null
            if ($c.Baseline) { $bl = "$tmp.baseline.txt"; Set-Content $bl $c.Baseline }
            $got = if ((Invoke-ScopeCheck $tmp $phase 'HEAD' $bl).Count -gt 0) { 1 } else { 0 }
            if ($bl) { Remove-Item $bl }
            $ok = $got -eq $c.Want
            if (-not $ok) { $failed++ }
            Write-Host ("[{0}] {1}: exit {2} (want {3})" -f ($(if ($ok) { 'ok' } else { 'FAIL' })), $c.Name, $got, $c.Want)
        }
        if ($failed -gt 0) { Write-Host "$failed self-test scenario(s) failed"; exit 1 }
        Write-Host 'check-worker-scope self-test: 6/6 ok'
        exit 0
    } finally {
        Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
    }
}

if ($SelfTest) { Invoke-SelfTest }
if (-not $Phase) { throw 'missing -Phase <phase.md>' }
$repoRoot = (git rev-parse --show-toplevel).Trim()
if (-not $Base) { $Base = (git merge-base main HEAD).Trim() }
$problems = Invoke-ScopeCheck $repoRoot (Resolve-Path -LiteralPath $Phase).Path $Base $Baseline
if ($problems.Count -gt 0) {
    Write-Host "Worker scope gate: RED ($($problems.Count) problem(s), base $Base)"
    $problems | ForEach-Object { Write-Host "  - $_" }
    exit 1
}
Write-Host "Worker scope gate: green (base $Base, phase $Phase)"
exit 0
