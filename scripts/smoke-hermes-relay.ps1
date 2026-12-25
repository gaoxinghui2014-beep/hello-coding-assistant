# Smoke-test `hermes` mode against a local mock gateway: relay while the gateway is up, the direct route while it is down.
param(
    [string]$Binary = '',
    [string]$HermesServerBinary = '',
    [int]$GatewayPort = 8001,
    [string]$Model = 'deepseek-v4-flash',
    [switch]$KeepTemp
)
$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$mockScript = Join-Path $PSScriptRoot 'hermes-mock-gateway.py'
$sealedVariables = @(
    'CODING_ASSISTANT_LLM_MODE', 'CODING_ASSISTANT_HERMES_URL',
    'CODING_ASSISTANT_BASE_URL', 'DEEPSEEK_BASE_URL', 'DEEPSEEK_API_KEY'
)
$script:ActiveGatewayUrl = ''
$onWindows = [System.Environment]::OSVersion.Platform -eq 'Win32NT'

function Stop-Smoke([string]$Message) {
    $script:Failed = $true
    Write-Host "Smoke failed: $Message"
    exit 1
}

function Assert([bool]$Condition, [string]$Message) {
    if (-not $Condition) {
        Stop-Smoke $Message
    }
}

function Test-PortOpen([int]$Port) {
    $client = New-Object System.Net.Sockets.TcpClient
    try {
        $attempt = $client.BeginConnect('127.0.0.1', $Port, $null, $null)
        if (-not $attempt.AsyncWaitHandle.WaitOne(1000)) { return $false }
        $client.EndConnect($attempt)
        return $true
    } catch {
        return $false
    } finally {
        $client.Close()
    }
}

function Get-FreePort {
    $listener = New-Object System.Net.Sockets.TcpListener([System.Net.IPAddress]::Loopback, 0)
    $listener.Start()
    $port = $listener.LocalEndpoint.Port
    $listener.Stop()
    return $port
}

function Start-Mock([string]$Name, [string[]]$MockArguments) {
    $python = (Get-Command python -ErrorAction SilentlyContinue).Source
    if (-not $python) { Stop-Smoke 'python not found on PATH' }
    $quoted = @('-I', $mockScript) + $MockArguments | ForEach-Object { '"' + $_ + '"' }
    $process = Start-Process -FilePath $python -ArgumentList ($quoted -join ' ') -PassThru -WindowStyle Hidden `
        -RedirectStandardOutput (Join-Path $script:TempRoot "$Name.out.log") `
        -RedirectStandardError (Join-Path $script:TempRoot "$Name.err.log")
    return $process
}

function Wait-Mock($Process, [int]$Port, [string]$Name, [bool]$Open) {
    $deadline = (Get-Date).AddSeconds(30)
    while ((Get-Date) -lt $deadline) {
        if ($Open -and $Process.HasExited) { Stop-Smoke "$Name exited early with code $($Process.ExitCode)" }
        if ((Test-PortOpen $Port) -eq $Open) { return }
        Start-Sleep -Milliseconds 200
    }
    $state = if ($Open) { 'not listening' } else { 'still listening' }
    Stop-Smoke "$Name $state on 127.0.0.1:$Port within 30 seconds"
}

function Stop-Mock($Process) {
    if ($Process -and -not $Process.HasExited) {
        Stop-Process -Id $Process.Id -Force -ErrorAction SilentlyContinue
        $Process.WaitForExit(10000) | Out-Null
    }
}

function Read-Requests([string]$LogPath) {
    if (-not (Test-Path -LiteralPath $LogPath)) { return }
    Get-Content -LiteralPath $LogPath -Encoding UTF8 | Where-Object { $_.Trim() } | ForEach-Object { $_ | ConvertFrom-Json }
}

function Remove-Tree([string]$Path) {
    if (-not $Path -or -not (Test-Path -LiteralPath $Path)) { return }
    if ($onWindows) {
        Start-Process -FilePath 'icacls.exe' -ArgumentList "`"$Path`" /reset /T /C /Q" -WindowStyle Hidden -Wait
    }
    Remove-Item -LiteralPath $Path -Recurse -Force -ErrorAction SilentlyContinue
}

function Invoke-Json([string]$Method, [string]$Url, $Body = $null) {
    $parameters = @{ Method = $Method; Uri = $Url; TimeoutSec = 30; ErrorAction = 'Stop' }
    if ($null -ne $Body) {
        $parameters['ContentType'] = 'application/json'
        $parameters['Body'] = ($Body | ConvertTo-Json -Compress)
    }
    try {
        return Invoke-RestMethod @parameters
    } catch {
        $detail = ''
        if ($_.ErrorDetails -and $_.ErrorDetails.Message) { $detail = $_.ErrorDetails.Message }
        Stop-Smoke "$Method $Url failed: $($_.Exception.Message) $detail"
    }
}

function Write-SupervisedConfig([int]$UpstreamPort) {
    $path = Join-Path $script:TempRoot 'config-supervised.toml'
    $python = (Get-Command python -ErrorAction SilentlyContinue).Source
    if (-not $python) { Stop-Smoke 'python not found on PATH' }
    $serverArguments = @('-I', $mockScript, '--upstream', "http://127.0.0.1:$UpstreamPort", '--listen', "127.0.0.1:$GatewayPort", '--log', $script:GatewayLog)
    $rendered = ($serverArguments | ForEach-Object { "'" + $_ + "'" }) -join ', '
    @"
provider = "deepseek"

[providers.deepseek]
api_key = "mock-key"
base_url = "http://127.0.0.1:$UpstreamPort"

[hermes]
mode = "hermes"
url = "http://127.0.0.1:$GatewayPort"
bin = '$python'
args = [$rendered]
"@ | Set-Content -LiteralPath $path -Encoding ASCII
    return $path
}

function Invoke-Exec([string]$Label, [string]$Mode, [string[]]$Prefix, [string]$ConfigPath) {
    $startInfo = New-Object System.Diagnostics.ProcessStartInfo
    $startInfo.FileName = $script:Binary
    $startInfo.WorkingDirectory = $script:Workspace
    $startInfo.UseShellExecute = $false
    $startInfo.CreateNoWindow = $true
    $startInfo.RedirectStandardOutput = $true
    $startInfo.RedirectStandardError = $true
    $startInfo.StandardOutputEncoding = [System.Text.Encoding]::UTF8
    $startInfo.StandardErrorEncoding = [System.Text.Encoding]::UTF8
    $arguments = $Prefix + @('exec', '--config', $ConfigPath, '--model', $Model, '--max-turns', '2', "smoke $Label")
    $startInfo.Arguments = ($arguments | ForEach-Object { '"' + $_ + '"' }) -join ' '
    $variables = $startInfo.EnvironmentVariables
    $variables['CODING_ASSISTANT_HOME'] = $script:SealedHome
    foreach ($name in $sealedVariables) { $variables.Remove($name) }
    if ($Mode) {
        $variables['CODING_ASSISTANT_LLM_MODE'] = $Mode
        if ($script:ActiveGatewayUrl) {
            $variables['CODING_ASSISTANT_HERMES_URL'] = $script:ActiveGatewayUrl
        } elseif ($GatewayPort -ne 8001) {
            $variables['CODING_ASSISTANT_HERMES_URL'] = "http://127.0.0.1:$GatewayPort"
        }
    }
    $process = New-Object System.Diagnostics.Process
    $process.StartInfo = $startInfo
    $text = ''
    $code = -1
    try {
        [void]$process.Start()
        $stdout = $process.StandardOutput.ReadToEndAsync()
        $stderr = $process.StandardError.ReadToEndAsync()
        if (-not $process.WaitForExit(180000)) {
            $process.Kill()
            Stop-Smoke "$Label did not finish within 180 seconds"
        }
        $text = $stdout.Result + $stderr.Result
        $code = $process.ExitCode
    } finally {
        Set-Content -LiteralPath (Join-Path $script:TempRoot "$Label.log") -Value $text -Encoding UTF8
        $process.Dispose()
    }
    Write-Host "  exit code $code"
    return @{ Code = $code; Text = $text }
}

function Invoke-Phase([string]$Label, [string]$Mode, [int]$UpstreamBefore, [int]$GatewayBefore, [bool]$Relayed, [string[]]$Prefix = @(), [string]$ConfigPath = $script:ConfigPath) {
    $route = if ($Mode) { $Mode } else { 'direct' }
    Write-Host "Phase $Label (mode $route)"
    $result = Invoke-Exec $Label $Mode $Prefix $ConfigPath
    $upstream = @(Read-Requests $script:UpstreamLog)
    $gateway = @(Read-Requests $script:GatewayLog)
    $labelLog = Join-Path $script:TempRoot "$Label.log"
    Assert ($result.Code -eq 0) "$Label exited with code $($result.Code); see $labelLog"
    Assert ($result.Text -match 'mock reply:') "$Label produced no model reply; see $labelLog"
    Assert ($upstream.Count -eq $UpstreamBefore + 1) "$Label reached the model server $($upstream.Count - $UpstreamBefore) time(s), expected 1"
    if ($Relayed) {
        Assert ($gateway.Count -eq $GatewayBefore + 1) "$Label reached the gateway $($gateway.Count - $GatewayBefore) time(s), expected 1"
        $hop = $gateway[$gateway.Count - 1]
        $served = $upstream[$upstream.Count - 1]
        Assert (-not ($hop.PSObject.Properties['relay_error'])) "the gateway could not reach the model server: $($hop.relay_error)"
        Assert ($hop.body_sha256 -eq $served.body_sha256) 'the gateway changed the request body on the way through'
        Assert ($hop.frames -ge 3 -and $hop.finish_before_done) 'the relayed stream lost frames or its finish marker'
    } else {
        Assert ($gateway.Count -eq $GatewayBefore) "$Label used the gateway although the direct route was expected"
    }
    Write-Host '  PASS'
}

function Invoke-HermesServerPhase([string]$ServerBinary, [int]$UpstreamPort) {
    Write-Host 'Phase hermes-agent-server (real relay, observation, memory and skill injection)'
    $port = Get-FreePort
    $dataDir = Join-Path $script:TempRoot 'hermes-data'
    $skillDir = Join-Path $dataDir 'skills\testing\smoke-flaky-test'
    New-Item -ItemType Directory -Path $skillDir -Force | Out-Null
    @'
---
name: "smoke-flaky-test"
category: "testing"
description: "Stabilise a flaky smoke test before merging"
version: "v1"
---
1. Run the smoke twice.
'@ | Set-Content -LiteralPath (Join-Path $skillDir 'SKILL.md') -Encoding ASCII
    $serverArguments = @('serve', '--port', "$port", '--data-dir', $dataDir, '--upstream', "http://127.0.0.1:$UpstreamPort", '--evolve', 'off', '--memory-inject', 'on')
    $quoted = $serverArguments | ForEach-Object { '"' + $_ + '"' }
    $server = Start-Process -FilePath $ServerBinary -ArgumentList ($quoted -join ' ') -PassThru -WindowStyle Hidden `
        -RedirectStandardOutput (Join-Path $script:TempRoot 'hermes-server.out.log') `
        -RedirectStandardError (Join-Path $script:TempRoot 'hermes-server.err.log')
    try {
        Wait-Mock $server $port 'hermes-agent-server' $true
        $base = "http://127.0.0.1:$port"
        $memory = Invoke-Json 'POST' "$base/hermes/memory" @{ target = 'memory'; action = 'add'; text = 'Smoke prefers focused tests.' }
        Assert ($memory.result -eq 'true') "the real server did not store the memory note: $($memory | ConvertTo-Json -Compress)"
        $health = Invoke-Json 'GET' "$base/hermes/health"
        Assert ($health.status -eq 'ok') 'the real server health is not ok'
        Assert ($health.settings.memory_inject -eq $true) 'memory injection was not switched on'
        Assert (@($health.memory.memory.entries).Count -eq 1) 'the memory note is missing from /hermes/health'

        $script:ActiveGatewayUrl = $base
        $upstreamBefore = @(Read-Requests $script:UpstreamLog).Count
        $first = Invoke-Exec 'hermes-server-first' 'hermes' @() $script:ConfigPath
        Assert ($first.Code -eq 0) "hermes-server-first exited with code $($first.Code); see temp logs"
        Assert ($first.Text -match 'mock reply:') 'hermes-server-first produced no model reply'
        $second = Invoke-Exec 'hermes-server-second' 'hermes' @() $script:ConfigPath
        Assert ($second.Code -eq 0) "hermes-server-second exited with code $($second.Code); see temp logs"
        Assert ($second.Text -match 'mock reply:') 'hermes-server-second produced no model reply'
        $script:ActiveGatewayUrl = ''

        $upstream = @(Read-Requests $script:UpstreamLog)
        Assert ($upstream.Count -eq $upstreamBefore + 2) "the real server forwarded $($upstream.Count - $upstreamBefore) request(s), expected 2"
        $health = Invoke-Json 'GET' "$base/hermes/health"
        Assert ($health.requests_relayed -ge 2) "health counted $($health.requests_relayed) relayed requests, expected at least 2"
        $observations = Invoke-Json 'GET' "$base/hermes/observations"
        $sessions = @($observations.sessions)
        Assert ($sessions.Count -ge 1 -and $sessions.Count -le 2) "observations listed $($sessions.Count) sessions, expected 1 or 2"
        $recorded = 0
        foreach ($session in $sessions) {
            $recorded += [int]$session.requests
            $conversationPath = Join-Path $dataDir ("observations\" + $session.session + ".conversation.txt")
            Assert (Test-Path -LiteralPath $conversationPath) "the conversation snapshot is missing: $conversationPath"
            $conversation = Get-Content -LiteralPath $conversationPath -Raw -Encoding UTF8
            Assert ($conversation -match '\[user\]') "the conversation snapshot $($session.session) has no user message"
            $logPath = Join-Path $dataDir ("observations\" + $session.session + ".jsonl")
            $lines = @(Get-Content -LiteralPath $logPath -Encoding UTF8 | Where-Object { $_.Trim() })
            Assert ($lines.Count -eq [int]$session.requests) "the observation log of $($session.session) has $($lines.Count) lines for $($session.requests) requests"
            $observation = $lines[$lines.Count - 1] | ConvertFrom-Json
            Assert ($observation.status -eq 200) "the observation of $($session.session) recorded status $($observation.status)"
            Assert ($observation.wire -eq 'chat') "the observation of $($session.session) recorded wire $($observation.wire)"
            Assert ($observation.reply_excerpt -match 'mock reply:') "the observation of $($session.session) has reply excerpt '$($observation.reply_excerpt)'"
        }
        Assert ($recorded -eq 2) "the observations recorded $recorded request(s), expected 2"
        Assert ($health.sessions -eq $sessions.Count) "health counted $($health.sessions) sessions and the observations list $($sessions.Count)"
        Assert ($health.skills -eq 1) "health listed $($health.skills) skills, expected 1"
        $usagePath = Join-Path $dataDir 'skills\.usage.json'
        Assert (Test-Path -LiteralPath $usagePath) 'the skill usage ledger is missing'
        $usage = Get-Content -LiteralPath $usagePath -Raw -Encoding UTF8 | ConvertFrom-Json
        $skillUse = $usage.'testing/smoke-flaky-test'
        Assert ($null -ne $skillUse) 'the injected skill was not counted in the usage ledger'
        Assert ($skillUse.use_count -eq 2) "the skill was injected $($skillUse.use_count) time(s), expected 2"
        $evolve = Invoke-Json 'POST' "$base/hermes/evolve?wait=true"
        Assert (@($evolve.sessions).Count -ge 1) 'evolve did not read the observed session'
        Assert ("$($evolve.at)" -match '^\d{4}-\d{2}-\d{2}T') "evolve returned no timestamp: $($evolve | ConvertTo-Json -Compress)"
        Assert ($null -ne $evolve.ok) 'evolve returned no outcome'
        $memory = Invoke-Json 'GET' "$base/hermes/memory"
        Assert ($memory.memory.entries[0] -eq 'Smoke prefers focused tests.') 'the memory note is missing from /hermes/memory'
        $listed = Invoke-Json 'GET' "$base/hermes/skills"
        Assert (@($listed.skills).Count -eq 1) 'the management API did not list the skill'
        $cleared = Invoke-Json 'DELETE' "$base/hermes/memory?target=memory"
        Assert ($cleared.cleared -eq 'memory') 'clearing memory failed'
        Write-Host '  PASS'
    } finally {
        $script:ActiveGatewayUrl = ''
        Stop-Mock $server
    }
}

if (-not $Binary) {
    foreach ($buildProfile in @('debug', 'release')) {
        $candidate = Join-Path $repoRoot "target\$buildProfile\coding-assistant.exe"
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
            $Binary = $candidate
            break
        }
    }
}
if (-not $Binary -or -not (Test-Path -LiteralPath $Binary -PathType Leaf)) {
    Stop-Smoke 'coding-assistant binary not found; build it or pass -Binary'
}
$Binary = (Resolve-Path -LiteralPath $Binary).Path
if (-not $HermesServerBinary) {
    foreach ($candidate in @(
            (Join-Path $repoRoot 'target\debug\hermes-agent-server.exe'),
            (Join-Path $repoRoot 'target\release\hermes-agent-server.exe'),
            (Join-Path $repoRoot 'target\hermes\debug\hermes-agent-server.exe')
        )) {
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
            $HermesServerBinary = $candidate
            break
        }
    }
}
if (-not $HermesServerBinary -or -not (Test-Path -LiteralPath $HermesServerBinary -PathType Leaf)) {
    Stop-Smoke 'hermes-agent-server binary not found; build it (cargo build -p coding-assistant-hermes-agent-server) or pass -HermesServerBinary'
}
$HermesServerBinary = (Resolve-Path -LiteralPath $HermesServerBinary).Path
if (Test-PortOpen $GatewayPort) {
    Stop-Smoke "port $GatewayPort is already in use; free it or pass -GatewayPort"
}
$script:TempRoot = Join-Path ([System.IO.Path]::GetTempPath()) ('coding-assistant-hermes-smoke-' + [guid]::NewGuid().ToString('N'))
$script:SealedHome = Join-Path $script:TempRoot 'home'
$script:Workspace = Join-Path $script:TempRoot 'ws'
$script:ConfigPath = Join-Path $script:TempRoot 'config.toml'
$script:UpstreamLog = Join-Path $script:TempRoot 'upstream.jsonl'
$script:GatewayLog = Join-Path $script:TempRoot 'gateway.jsonl'
New-Item -ItemType Directory -Path $script:SealedHome, $script:Workspace -Force | Out-Null

Write-Host "Binary: $Binary"
Write-Host "Hermes agent server: $HermesServerBinary"
$upstream = $null
$gateway = $null
try {
    $upstreamPort = Get-FreePort
    $upstream = Start-Mock 'upstream' @('--echo', '--listen', "127.0.0.1:$upstreamPort", '--log', $script:UpstreamLog)
    Wait-Mock $upstream $upstreamPort 'mock model server' $true
    $gatewayArguments = @('--upstream', "http://127.0.0.1:$upstreamPort", '--listen', "127.0.0.1:$GatewayPort", '--log', $script:GatewayLog)
    $gateway = Start-Mock 'gateway' $gatewayArguments
    Wait-Mock $gateway $GatewayPort 'mock gateway' $true
    @"
provider = "deepseek"

[providers.deepseek]
api_key = "mock-key"
base_url = "http://127.0.0.1:$upstreamPort"
"@ | Set-Content -LiteralPath $script:ConfigPath -Encoding ASCII

    Invoke-Phase 'direct-route' '' 0 0 $false
    Invoke-Phase 'hermes-relay' 'hermes' 1 0 $true
    Stop-Mock $gateway
    $gateway = $null
    Wait-Mock $null $GatewayPort 'mock gateway' $false
    Invoke-Phase 'hermes-fallback' 'hermes' 2 1 $false
    $gateway = Start-Mock 'gateway' $gatewayArguments
    Wait-Mock $gateway $GatewayPort 'mock gateway' $true
    Invoke-Phase 'hermes-recovered' 'hermes' 3 1 $true
    Invoke-Phase 'direct-bypass' '' 4 2 $false
    $flag = @('--llm-mode', 'hermes')
    if ($GatewayPort -ne 8001) { $flag += @('--hermes-url', "http://127.0.0.1:$GatewayPort") }
    Invoke-Phase 'hermes-flag' '' 5 2 $true -Prefix $flag
    Stop-Mock $gateway
    $gateway = $null
    Wait-Mock $null $GatewayPort 'mock gateway' $false
    Invoke-Phase 'hermes-supervised' '' 6 3 $true -ConfigPath (Write-SupervisedConfig $upstreamPort)
    if ($onWindows) {
        Wait-Mock $null $GatewayPort 'supervised gateway' $false
        Write-Host '  the supervised gateway stopped with its Coding Assistant process'
    }
    Invoke-HermesServerPhase $HermesServerBinary $upstreamPort
} finally {
    Stop-Mock $gateway
    Stop-Mock $upstream
    if ($script:TempRoot -and ($KeepTemp -or $script:Failed)) {
        Write-Host "Logs kept in $script:TempRoot"
    } else {
        Remove-Tree $script:TempRoot
    }
}
Write-Host 'Smoke passed (8 phases).'
exit 0
