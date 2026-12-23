@echo off
setlocal EnableExtensions
cd /d "%~dp0"

if not exist ".codewhale-server.pid" goto :no_pid
set /p PID=<.codewhale-server.pid
if not defined PID goto :no_pid
tasklist /FI "PID eq %PID%" /FO CSV 2>nul | findstr /I "codewhale.exe" >nul
if errorlevel 1 goto :cleanup
taskkill /PID %PID% /T /F >nul 2>nul
echo [stop] codewhale runtime stopped, pid %PID%

:cleanup
del ".codewhale-server.pid" >nul 2>nul
exit /b 0

:no_pid
echo [stop] no .codewhale-server.pid found, nothing to stop
exit /b 0
