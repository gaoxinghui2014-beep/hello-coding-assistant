# Verify a delivery tree against manifest.json and prove its binary starts; prints "Smoke passed" on success.
param(
    [string]$DeliveryRoot = 'delivery',
    [int]$TimeoutSeconds = 60
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'delivery-common.ps1')

function Stop-Smoke([string]$Message) {
    Write-Host "Smoke failed: $Message"
    exit 1
}

function Test-HermesGateway([string]$Executable, [string]$DataDir, [int]$TimeoutSeconds) {
    $arguments = "serve --port 8001 --data-dir `"$DataDir`" --evolve off"
    $process = Start-Process -FilePath $Executable -ArgumentList $arguments -PassThru -WindowStyle Hidden
    try {
        $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
        while ((Get-Date) -lt $deadline) {
            if ($process.HasExited) { return "gateway exited early with code $($process.ExitCode)" }
            try {
                $response = Invoke-WebRequest -Uri 'http://127.0.0.1:8001/hermes/health' -UseBasicParsing -TimeoutSec 2
                if ($response.StatusCode -eq 200) {
                    $health = $response.Content | ConvertFrom-Json
                    if ($health.status -eq 'ok') {
                        Write-Host "Hermes agent server reachable on 127.0.0.1:8001 (version $($health.version))."
                        return ''
                    }
                }
            } catch {
            }
            Start-Sleep -Milliseconds 500
        }
        return "gateway not reachable on 127.0.0.1:8001 within $TimeoutSeconds seconds"
    } finally {
        if (-not $process.HasExited) {
            Stop-Process -Id $process.Id -Force
            $process.WaitForExit(10000) | Out-Null
        }
    }
}

$deliveryRoot = Resolve-DeliveryRoot $DeliveryRoot
if (-not (Test-Path -LiteralPath $deliveryRoot -PathType Container)) {
    Stop-Smoke "delivery root not found: $deliveryRoot"
}
$manifest = Get-DeliveryManifest $deliveryRoot
$problems = Get-DeliveryProblems $deliveryRoot $manifest
if ($problems.Count -gt 0) {
    $problems | ForEach-Object { Write-Host "FAIL $_" }
    Stop-Smoke "$(@($problems).Count) file(s) do not match manifest.json"
}
Write-Host "Manifest verified: $(@($manifest.files).Count) files and $(@($manifest.directories).Count) directories ($($manifest.name) $($manifest.version))."

$binary = Join-Path $deliveryRoot $manifest.binary
if (-not (Test-Path -LiteralPath $binary -PathType Leaf)) {
    Stop-Smoke "binary not found: $binary"
}

$smokeHome = [System.IO.Path]::Combine($deliveryRoot, 'data/smoke-home')
$previousHome = $env:CODING_ASSISTANT_HOME
try {
    New-Item -ItemType Directory -Force -Path $smokeHome | Out-Null
    $env:CODING_ASSISTANT_HOME = $smokeHome
    $versionOutput = (& $binary --version | Out-String).Trim()
    if ($LASTEXITCODE -ne 0) { Stop-Smoke "`"$binary --version`" exited with code $LASTEXITCODE" }
    if ($versionOutput -notmatch ('coding-assistant\s+' + [regex]::Escape([string]$manifest.version))) {
        Stop-Smoke "unexpected version output: $versionOutput"
    }
    Write-Host "Binary starts: $versionOutput"
    & $binary --help | Out-Null
    if ($LASTEXITCODE -ne 0) { Stop-Smoke "`"$binary --help`" exited with code $LASTEXITCODE" }
    Write-Host 'Binary help: exit 0.'
} finally {
    $env:CODING_ASSISTANT_HOME = $previousHome
    if (Test-Path -LiteralPath $smokeHome) {
        Remove-Item -LiteralPath $smokeHome -Recurse -Force -ErrorAction SilentlyContinue
    }
}

$hermes = @($manifest.files) | Where-Object { $_.path -eq 'bin/hermes-agent-server.exe' } | Select-Object -First 1
if ($hermes) {
    $hermesData = [System.IO.Path]::Combine($deliveryRoot, 'hermes/data')
    New-Item -ItemType Directory -Force -Path $hermesData | Out-Null
    $gatewayProblem = Test-HermesGateway ([System.IO.Path]::Combine($deliveryRoot, $hermes.path)) $hermesData $TimeoutSeconds
    if ($gatewayProblem) { Stop-Smoke $gatewayProblem }
} else {
    Write-Host 'Hermes gateway: not bundled; the delivery runs in direct LLM mode (plan gate G1, degraded branch).'
}

Write-Host 'No model turn was exercised: it needs provider credentials or a gateway.'
Write-Host 'Smoke passed'
exit 0
