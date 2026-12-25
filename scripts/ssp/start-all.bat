@echo off
REM Coding Assistant start-all launcher (Windows CMD).
REM Starts the Coding Assistant Runtime API / web client dev stack. See scripts\ssp\start-all.mjs.
setlocal
where node >nul 2>&1
if errorlevel 1 (
    echo [start-all][ERROR] node not found in PATH
    exit /b 1
)
node "%~dp0start-all.mjs" %*
exit /b %errorlevel%
