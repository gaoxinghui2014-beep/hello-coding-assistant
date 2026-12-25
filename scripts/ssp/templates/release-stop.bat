@echo off
setlocal EnableExtensions
cd /d "%~dp0"

if not exist ".coding-assistant-server.pid" goto :no_pid
set /p PID=<.coding-assistant-server.pid
if not defined PID goto :no_pid
tasklist /FI "PID eq %PID%" /FO CSV 2>nul | findstr /I "coding-assistant.exe" >nul
if errorlevel 1 goto :cleanup
taskkill /PID %PID% /T /F >nul 2>nul
echo [stop] coding-assistant runtime stopped, pid %PID%

:cleanup
del ".coding-assistant-server.pid" >nul 2>nul
exit /b 0

:no_pid
echo [stop] no .coding-assistant-server.pid found, nothing to stop
exit /b 0
