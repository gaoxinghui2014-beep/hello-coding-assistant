@echo off
setlocal EnableExtensions
cd /d "%~dp0"

set "PORT=%CODEWHALE_RUNTIME_PORT%"
if "%PORT%"=="" set "PORT=7878"

if not exist ".codewhale-runtime-token" call :mint_token
if not defined CODEWHALE_RUNTIME_TOKEN set /p CODEWHALE_RUNTIME_TOKEN=<.codewhale-runtime-token

if not exist ".codewhale-server.pid" goto :launch
set /p OLDPID=<.codewhale-server.pid
if not defined OLDPID goto :launch
tasklist /FI "PID eq %OLDPID%" /FO CSV 2>nul | findstr /I "codewhale.exe" >nul
if errorlevel 1 goto :launch
echo [start] codewhale runtime already running, pid %OLDPID%
exit /b 0

:launch
if not exist "logs" mkdir "logs"
powershell -NoProfile -Command "$env:CODEWHALE_RUNTIME_TOKEN=$env:CODEWHALE_RUNTIME_TOKEN; $p=Start-Process -FilePath '.\codewhale.exe' -ArgumentList @('app-server','--http','--host','127.0.0.1','--port','%PORT%') -WorkingDirectory (Get-Location).Path -RedirectStandardOutput 'logs\server.log' -RedirectStandardError 'logs\server-error.log' -WindowStyle Hidden -PassThru; Set-Content -NoNewline -Encoding ascii '.codewhale-server.pid' $p.Id"
if errorlevel 1 (
    echo [start][ERROR] failed to launch codewhale.exe
    exit /b 1
)
echo [start] Codewhale Runtime API listening on http://127.0.0.1:%PORT%
echo [start] token file: .codewhale-runtime-token
echo [start] logs: logs\server.log
exit /b 0

:mint_token
powershell -NoProfile -Command "$b=New-Object byte[] 32; [Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($b); ([BitConverter]::ToString($b) -replace '-','').ToLowerInvariant() | Set-Content -NoNewline -Encoding ascii '.codewhale-runtime-token'"
exit /b 0
