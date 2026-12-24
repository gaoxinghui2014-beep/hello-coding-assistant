# Smoke-test `hermes` mode against a local mock gateway: relay while the gateway is up, the direct route while it is down.
param(
    [string]$Binary = '',
    [int]$GatewayPort = 8001,
    [string]$Model = 'deepseek-v4-flash',
    [switch]$KeepTemp
)
$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$mockScript = Join-Path $PSScriptRoot 'hermes-mock-gateway.py'
$sealedVariables = @(
    'CODEWHALE_LLM_MODE', 'CODING_ASSISTANT_LLM_MODE', 'CODEWHALE_HERMES_URL', 'CODING_ASSISTANT_HERMES_URL',
    'CODEWHALE_BASE_URL', 'DEEPSEEK_BASE_URL', 'DEEPSEEK_API_KEY'
)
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
    Get-Content -LiteralPath $LogPath | Where-Object { $_.Trim() } | ForEach-Object { $_ | ConvertFrom-Json }
}

function Remove-Tree([string]$Path) {
    if (-not $Path -or -not (Test-Path -LiteralPath $Path)) { return }
    if ($onWindows) {
        Start-Process -FilePath 'icacls.exe' -ArgumentList "`"$Path`" /reset /T /C /Q" -WindowStyle Hidden -Wait
    }
    Remove-Item -LiteralPath $Path -Recurse -Force -ErrorAction SilentlyContinue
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

function Invoke-Exec([string]$Label, [string]$Mode, [string[]]$Prefix, [string]$ConfigPath, [string]$ModeVariable = 'CODEWHALE_LLM_MODE') {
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
    $variables['CODEWHALE_HOME'] = $script:SealedHome
    foreach ($name in $sealedVariables) { $variables.Remove($name) }
    if ($Mode) {
        $variables[$ModeVariable] = $Mode
        if ($GatewayPort -ne 8001) { $variables['CODEWHALE_HERMES_URL'] = "http://127.0.0.1:$GatewayPort" }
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

function Invoke-Phase([string]$Label, [string]$Mode, [int]$UpstreamBefore, [int]$GatewayBefore, [bool]$Relayed, [string[]]$Prefix = @(), [string]$ConfigPath = $script:ConfigPath, [string]$ModeVariable = 'CODEWHALE_LLM_MODE') {
    $route = if ($Mode) { $Mode } else { 'direct' }
    Write-Host "Phase $Label (mode $route)"
    $result = Invoke-Exec $Label $Mode $Prefix $ConfigPath $ModeVariable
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

if (-not $Binary) {
    foreach ($buildProfile in @('debug', 'release')) {
        $candidate = Join-Path $repoRoot "target\$buildProfile\codewhale.exe"
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
            $Binary = $candidate
            break
        }
    }
}
if (-not $Binary -or -not (Test-Path -LiteralPath $Binary -PathType Leaf)) {
    Stop-Smoke 'codewhale binary not found; build it or pass -Binary'
}
$Binary = (Resolve-Path -LiteralPath $Binary).Path
if (Test-PortOpen $GatewayPort) {
    Stop-Smoke "port $GatewayPort is already in use; free it or pass -GatewayPort"
}
$script:TempRoot = Join-Path ([System.IO.Path]::GetTempPath()) ('codewhale-hermes-smoke-' + [guid]::NewGuid().ToString('N'))
$script:SealedHome = Join-Path $script:TempRoot 'home'
$script:Workspace = Join-Path $script:TempRoot 'ws'
$script:ConfigPath = Join-Path $script:TempRoot 'config.toml'
$script:UpstreamLog = Join-Path $script:TempRoot 'upstream.jsonl'
$script:GatewayLog = Join-Path $script:TempRoot 'gateway.jsonl'
New-Item -ItemType Directory -Path $script:SealedHome, $script:Workspace -Force | Out-Null

Write-Host "Binary: $Binary"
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
    Invoke-Phase 'hermes-legacy-env' 'hermes' 5 2 $true -ModeVariable 'CODING_ASSISTANT_LLM_MODE'
    $flag = @('--llm-mode', 'hermes')
    if ($GatewayPort -ne 8001) { $flag += @('--hermes-url', "http://127.0.0.1:$GatewayPort") }
    Invoke-Phase 'hermes-flag' '' 6 3 $true -Prefix $flag
    Stop-Mock $gateway
    $gateway = $null
    Wait-Mock $null $GatewayPort 'mock gateway' $false
    Invoke-Phase 'hermes-supervised' '' 7 4 $true -ConfigPath (Write-SupervisedConfig $upstreamPort)
    if ($onWindows) {
        Wait-Mock $null $GatewayPort 'supervised gateway' $false
        Write-Host '  the supervised gateway stopped with its Codewhale process'
    }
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
