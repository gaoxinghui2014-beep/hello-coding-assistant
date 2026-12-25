# Build a self-verifying delivery tree for hello-coding-assistant; user data under data/ and hermes/ is preserved.
param(
    [string]$OutputRoot = 'delivery',
    [string]$Configuration = 'release',
    [string]$HermesBin = '',
    [switch]$SkipBuildApp,
    [switch]$SkipBuildHermes,
    [switch]$DryRun,
    [switch]$Force,
    [switch]$Verify,
    [switch]$isLicensedDuringPackaging,
    [string]$LicensePrivateKeyPath = '',
    [string]$LicenseStartTimestampSeconds = '',
    [string]$LicenseEndMac = '',
    [string]$LicensePublicKeyId = ''
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'delivery-common.ps1')

function Get-ManifestValue([string]$Path, [string]$Pattern, [string]$Label) {
    $match = Select-String -LiteralPath $Path -Pattern $Pattern | Select-Object -First 1
    if (-not $match) { throw "$Label not found in $Path" }
    return $match.Matches[0].Groups[1].Value
}

function Get-GitState([string]$RepoRoot) {
    if (-not (Get-Command git -ErrorAction SilentlyContinue)) { return @{ sha = 'unknown'; dirty = $null } }
    try {
        $sha = (git -C $RepoRoot rev-parse HEAD 2>$null | Out-String).Trim()
        $dirty = [bool](git -C $RepoRoot status --porcelain 2>$null)
        return @{ sha = $sha; dirty = $dirty }
    } catch {
        return @{ sha = 'unknown'; dirty = $null }
    }
}

function New-UsageText([string]$Version, [string]$BinaryName) {
    $text = @"
# hello-coding-assistant $Version

Self-contained delivery of Coding Assistant $Version. Every shipped file is listed in
``manifest.json`` with its SHA-256; ``build-delivery.ps1 -Verify`` re-checks them.

## Start / 启动

- Interactive TUI / 交互模式: ``$BinaryName``
- One-shot prompt / 单次运行: ``$BinaryName exec "your prompt"``
- Diagnostics / 自检: ``$BinaryName doctor``
- Use a config from this folder / 使用本目录配置: ``$BinaryName --config config\config.toml``

## Configure / 配置

1. Copy ``config\config.example.toml`` to ``config\config.toml`` and set your
   provider, model and preferences. Routing, model and base URL settings belong
   in ``config.toml``, CLI flags or the launching shell, never in ``.env``.
2. Copy ``config\.env.example`` to ``.env`` in your workspace and put provider
   API keys there. Keep ``.env`` out of version control.

## Data / 数据目录

- ``data\prompt_history\`` prompt history
- ``data\logs\`` runtime logs
- ``hermes\data\`` Hermes gateway memory (only when a gateway binary is bundled)

Rebuilding with ``build-delivery.ps1`` replaces binaries, templates and
``manifest.json`` only; everything under ``data\`` and ``hermes\data\`` is kept.
``-Force`` deletes the whole delivery tree first.

## Verify / 校验

- ``scripts\build-delivery.ps1 -OutputRoot <this folder> -Verify``: exit 0 when
  every file matches ``manifest.json``.
- ``scripts\smoke-delivery.ps1 -DeliveryRoot <this folder>``: verifies the tree
  and starts the binary; prints ``Smoke passed``.
"@
    return ($text -replace "`r`n", "`n") + "`n"
}

if ($isLicensedDuringPackaging) {
    throw '-isLicensedDuringPackaging needs the licence pipeline (plan milestone M7), which is not implemented yet.'
}

$repoRoot = Get-RepoRoot
$outputRootPath = Resolve-DeliveryRoot $OutputRoot

if ($Verify) {
    $manifest = Get-DeliveryManifest $outputRootPath
    $problems = Get-DeliveryProblems $outputRootPath $manifest
    if ($problems.Count -gt 0) {
        $problems | ForEach-Object { Write-Host "FAIL $_" }
        exit 1
    }
    Write-Host "Verify passed: $(@($manifest.files).Count) files and $(@($manifest.directories).Count) directories match manifest.json ($($manifest.name) $($manifest.version))"
    exit 0
}

$version = Get-ManifestValue (Join-Path $repoRoot 'Cargo.toml') '^version = "([^"]+)"' 'workspace version'
$toolchain = Get-ManifestValue (Join-Path $repoRoot 'rust-toolchain.toml') '^channel = "([^"]+)"' 'toolchain channel'
$gitState = Get-GitState $repoRoot
$profileDirectory = if ($Configuration -eq 'release') { 'release' } else { 'debug' }
$appBinary = Join-Path $repoRoot (Join-Path 'target' (Join-Path $profileDirectory 'coding-assistant.exe'))

if (-not $SkipBuildApp -and -not $DryRun) {
    $env:CODING_ASSISTANT_BUILD_SHA = $gitState.sha
    if ($Configuration -eq 'release') {
        Write-Host 'Building coding-assistant-cli (release)...'
        Invoke-Native 'cargo' @('build', '--locked', '--release', '-p', 'coding-assistant-cli')
    } else {
        Write-Host 'Building coding-assistant-cli (debug)...'
        Invoke-Native 'cargo' @('build', '--locked', '-p', 'coding-assistant-cli')
    }
}
if (-not (Test-Path -LiteralPath $appBinary -PathType Leaf)) {
    throw "coding-assistant.exe not found at $appBinary; build it first or drop -SkipBuildApp."
}

$hermesSource = ''
$hermesBinary = Join-Path $repoRoot (Join-Path 'target' (Join-Path $profileDirectory 'hermes-agent-server.exe'))
if ($SkipBuildHermes) {
    Write-Host 'Hermes gateway binary skipped (-SkipBuildHermes): the delivery runs in direct LLM mode.'
} elseif ($HermesBin) {
    $hermesSource = (Resolve-Path -LiteralPath $HermesBin).Path
    if (-not (Test-Path -LiteralPath $hermesSource -PathType Leaf)) { throw "Hermes binary is not a file: $hermesSource" }
} else {
    if (-not $DryRun -and -not (Test-Path -LiteralPath $hermesBinary -PathType Leaf)) {
        Write-Host 'Building coding-assistant-hermes-agent-server...'
        $hermesArguments = if ($Configuration -eq 'release') {
            @('build', '--locked', '--release', '-p', 'coding-assistant-hermes-agent-server')
        } else {
            @('build', '--locked', '-p', 'coding-assistant-hermes-agent-server')
        }
        Invoke-Native 'cargo' $hermesArguments
    }
    if (Test-Path -LiteralPath $hermesBinary -PathType Leaf) {
        $hermesSource = $hermesBinary
    } else {
        Write-Host 'No hermes-agent-server binary available: the delivery runs in direct LLM mode.'
    }
}

$plan = @(
    @{ source = $appBinary; path = 'coding-assistant.exe'; kind = 'artifact' },
    @{ source = (Join-Path $repoRoot 'config.example.toml'); path = 'config/config.example.toml'; kind = 'template' },
    @{ source = (Join-Path $repoRoot '.env.example'); path = 'config/.env.example'; kind = 'template' }
)
if ($hermesSource) {
    $plan += @{ source = $hermesSource; path = 'bin/hermes-agent-server.exe'; kind = 'artifact' }
}
$directories = @('config', 'data/prompt_history', 'data/logs', 'hermes/data')

if ($Force -and (Test-Path -LiteralPath $outputRootPath)) {
    if ($DryRun) {
        Write-Host "-Force would delete the whole tree at $outputRootPath (including user data)."
    } else {
        Write-Host "-Force: deleting the whole tree at $outputRootPath (including user data)."
        Remove-Item -LiteralPath $outputRootPath -Recurse -Force
    }
}

$actions = @()
foreach ($entry in $plan) {
    $destination = [System.IO.Path]::Combine($outputRootPath, $entry.path)
    $state = 'add'
    if (Test-Path -LiteralPath $destination -PathType Leaf) {
        $state = if ((Get-FileSha256 $destination) -eq (Get-FileSha256 $entry.source)) { 'keep' } else { 'replace' }
    }
    $actions += [pscustomobject]@{ state = $state; path = $entry.path; kind = $entry.kind; source = $entry.source }
}

Write-Host "hello-coding-assistant $version  (coding-assistant $Configuration, toolchain $toolchain, git $($gitState.sha)$(if ($gitState.dirty) { ' +uncommitted' } else { '' }))"
Write-Host "OutputRoot: $outputRootPath"
foreach ($action in $actions) {
    Write-Host ("  {0,-8} {1,-9} {2}" -f $action.state, $action.kind, $action.path)
}
foreach ($directory in $directories) {
    Write-Host ("  {0,-8} {1,-9} {2}" -f 'ensure', 'directory', "$directory/")
}
Write-Host ("  {0,-8} {1,-9} {2}" -f 'write', 'manifest', 'manifest.json')
Write-Host ("  {0,-8} {1,-9} {2}" -f 'write', 'usage', 'USAGE.md')
Write-Host '  keep      user      data/, hermes/data/, config/config.toml, config/.env'

if ($DryRun) {
    Write-Host 'DryRun: nothing was written.'
    exit 0
}

foreach ($directory in $directories) {
    New-Item -ItemType Directory -Force -Path ([System.IO.Path]::Combine($outputRootPath, $directory)) | Out-Null
}
$files = @()
foreach ($entry in $plan) {
    $destination = [System.IO.Path]::Combine($outputRootPath, $entry.path)
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $destination) | Out-Null
    $needsCopy = -not (Test-Path -LiteralPath $destination -PathType Leaf)
    if (-not $needsCopy) {
        $needsCopy = (Get-FileSha256 $destination) -ne (Get-FileSha256 $entry.source)
    }
    if ($needsCopy) {
        Copy-Item -LiteralPath $entry.source -Destination $destination -Force
    }
    $files += [ordered]@{ path = $entry.path; kind = $entry.kind; sha256 = (Get-FileSha256 $destination); bytes = (Get-Item -LiteralPath $destination).Length }
}

$usagePath = Join-Path $outputRootPath 'USAGE.md'
Write-Utf8NoBom $usagePath (New-UsageText $version 'coding-assistant.exe')
$files += [ordered]@{ path = 'USAGE.md'; kind = 'generated'; sha256 = (Get-FileSha256 $usagePath); bytes = (Get-Item -LiteralPath $usagePath).Length }

$manifest = [ordered]@{
    name = 'hello-coding-assistant'
    binary = 'coding-assistant.exe'
    version = $version
    configuration = $Configuration
    built_at = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
    toolchain = $toolchain
    git_sha = $gitState.sha
    git_dirty = $gitState.dirty
    llm_mode = $(if ($hermesSource) { 'hermes-capable' } else { 'direct-only' })
    directories = $directories
    files = $files
}
Write-Utf8NoBom (Join-Path $outputRootPath 'manifest.json') (($manifest | ConvertTo-Json -Depth 5) + "`n")

$problems = Get-DeliveryProblems $outputRootPath (Get-DeliveryManifest $outputRootPath)
if ($problems.Count -gt 0) {
    $problems | ForEach-Object { Write-Host "FAIL $_" }
    Write-Host 'Self-check failed.'
    exit 1
}
Write-Host "Self-check passed: $(@($files).Count) files and $($directories.Count) directories match manifest.json."
exit 0
