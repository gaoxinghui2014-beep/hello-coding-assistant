@echo off
setlocal EnableExtensions
cd /d "%~dp0"

set "PORT=%CODING_ASSISTANT_RUNTIME_PORT%"
if "%PORT%"=="" set "PORT=7878"

if not exist ".coding-assistant-runtime-token" call :mint_token
if not defined CODING_ASSISTANT_RUNTIME_TOKEN set /p CODING_ASSISTANT_RUNTIME_TOKEN=<.coding-assistant-runtime-token

if not exist ".coding-assistant-server.pid" goto :launch
set /p OLDPID=<.coding-assistant-server.pid
if not defined OLDPID goto :launch
tasklist /FI "PID eq %OLDPID%" /FO CSV 2>nul | findstr /I "coding-assistant.exe" >nul
if errorlevel 1 goto :launch
echo [start] coding-assistant runtime already running, pid %OLDPID%
exit /b 0

:launch
if not exist "logs" mkdir "logs"
powershell -NoProfile -Command "$env:CODING_ASSISTANT_RUNTIME_TOKEN=$env:CODING_ASSISTANT_RUNTIME_TOKEN; $p=Start-Process -FilePath '.\coding-assistant.exe' -ArgumentList @('app-server','--http','--host','127.0.0.1','--port','%PORT%') -WorkingDirectory (Get-Location).Path -RedirectStandardOutput 'logs\server.log' -RedirectStandardError 'logs\server-error.log' -WindowStyle Hidden -PassThru; Set-Content -NoNewline -Encoding ascii '.coding-assistant-server.pid' $p.Id"
if errorlevel 1 (
    echo [start][ERROR] failed to launch coding-assistant.exe
    exit /b 1
)
echo [start] Coding Assistant Runtime API listening on http://127.0.0.1:%PORT%
echo [start] token file: .coding-assistant-runtime-token
echo [start] logs: logs\server.log
exit /b 0

:mint_token
powershell -NoProfile -Command "$b=New-Object byte[] 32; [Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($b); ([BitConverter]::ToString($b) -replace '-','').ToLowerInvariant() | Set-Content -NoNewline -Encoding ascii '.coding-assistant-runtime-token'"
exit /b 0
