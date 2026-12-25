@echo off
set NO_ANIMATIONS=1
where wt >nul 2>nul
if "%ERRORLEVEL%"=="0" (
    wt --title Coding Assistant cmd /k "%~dp0coding-assistant.exe"
) else (
    "%~dp0coding-assistant.exe"
)
