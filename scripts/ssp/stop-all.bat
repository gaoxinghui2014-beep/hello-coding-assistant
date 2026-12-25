@echo off
REM Coding Assistant stop-all launcher (Windows CMD).
REM Stops processes started by start-all. See scripts\ssp\stop-all.mjs.
setlocal
where node >nul 2>&1
if errorlevel 1 (
    echo [stop-all][ERROR] node not found in PATH
    exit /b 1
)
node "%~dp0stop-all.mjs" %*
exit /b %errorlevel%
