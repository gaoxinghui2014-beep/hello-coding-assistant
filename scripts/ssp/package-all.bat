@echo off
setlocal EnableExtensions

rem ================================================================
rem  Hello Coding Assistant (Coding Assistant) - Package All
rem  Targets: all / runtime / cli / npm / bridges / extension
rem  Usage  : package-all.bat [target] [-o <output-root>]
rem           target   : all / runtime / cli / npm / bridges / extension (default all)
rem                      runtime   = cli + docs + release launchers + SHA256SUMS
rem                      cli       = coding-assistant.exe + cod.exe only
rem                      npm       = npm/coding-assistant + npm/runtime-sdk wrappers
rem                      bridges   = integrations/* chat bridges (prod node_modules)
rem                      extension = VS Code extension compile + VSIX
rem                      all       = runtime + npm + bridges + extension
rem           -o dir   : custom output root (default <repo>\release)
rem  Output : <output-root>\coding-assistant-<timestamp>\
rem  Logs   : <repo>\logs\package-<timestamp>-<target>.log
rem
rem  Env    : CODING_ASSISTANT_PROFILE=release|dist (default release)
rem           CODING_ASSISTANT_PACKAGE_BIN=path to a prebuilt coding-assistant.exe (skips cargo build)
rem           SKIP_GATES=1 skips cargo fmt gate
rem           SKIP_NPM=1 skips npm wrappers (all)
rem           SKIP_BRIDGES=1 skips chat bridges (all)
rem           SKIP_EXTENSION=1 skips VS Code extension (all)
rem           all/runtime run gates before building and write SHA256SUMS
rem ================================================================

set "ROOT=%~dp0..\.."
for %%i in ("%ROOT%") do set "ROOT=%%~fi"
cd /d "%ROOT%"
if errorlevel 1 goto :fail_root

set "PART="
set "OUTROOT="
if /i "%~1"=="-h" goto :help_done
if /i "%~1"=="--help" goto :help_done
if /i "%~1"=="/?" goto :help_done
call :parse_args %*
if errorlevel 2 goto :help_done
if errorlevel 1 goto :usage_error
if "%PART%"=="" set "PART=all"

if /i not "%PART%"=="all" if /i not "%PART%"=="runtime" if /i not "%PART%"=="cli" if /i not "%PART%"=="npm" if /i not "%PART%"=="bridges" if /i not "%PART%"=="extension" goto :usage_error
if "%OUTROOT%"=="" set "OUTROOT=%ROOT%\release"
for %%i in ("%OUTROOT%") do set "OUTROOT=%%~fi"

set "PROFILE=release"
if defined CODING_ASSISTANT_PROFILE set "PROFILE=%CODING_ASSISTANT_PROFILE%"
if /i not "%PROFILE%"=="release" if /i not "%PROFILE%"=="dist" (
    echo [package][ERROR] invalid CODING_ASSISTANT_PROFILE=%PROFILE% ^(expected release or dist^)
    exit /b 2
)

for /f %%i in ('powershell -NoProfile -Command "Get-Date -Format yyyyMMdd-HHmmss"') do set "TS=%%i"
set "OUT=%OUTROOT%\coding-assistant-%TS%"
set "LOGDIR=%ROOT%\logs"
if not exist "%LOGDIR%" mkdir "%LOGDIR%"
set "CLILOG=%LOGDIR%\package-%TS%-cli.log"
set "NPMLOG=%LOGDIR%\package-%TS%-npm.log"
set "BRLOG=%LOGDIR%\package-%TS%-bridges.log"
set "EXTLOG=%LOGDIR%\package-%TS%-extension.log"
set "GATELOG=%LOGDIR%\package-%TS%-gates.log"

if not exist "%OUT%" mkdir "%OUT%"
if errorlevel 1 goto :fail_root

> "%OUT%\package-build.log" echo hello-coding-assistant package
>> "%OUT%\package-build.log" echo target=%PART%
>> "%OUT%\package-build.log" echo profile=%PROFILE%
>> "%OUT%\package-build.log" echo created=%DATE% %TIME%
>> "%OUT%\package-build.log" echo root=%ROOT%

echo ================================================================
echo  Coding Assistant package-all  target=%PART%  profile=%PROFILE%
echo  output: %OUT%
echo ================================================================

call :check_tools
if errorlevel 1 goto :fail

if /i "%PART%"=="all" (
    call :run_gates
    if errorlevel 1 goto :fail
)
if /i "%PART%"=="runtime" (
    call :run_gates
    if errorlevel 1 goto :fail
)

if /i "%PART%"=="all" goto :build_all
if /i "%PART%"=="runtime" goto :build_runtime
if /i "%PART%"=="cli" goto :only_cli
if /i "%PART%"=="npm" goto :only_npm
if /i "%PART%"=="bridges" goto :only_bridges
if /i "%PART%"=="extension" goto :only_extension
goto :usage_error

:only_cli
call :build_cli
if errorlevel 1 goto :fail
goto :done

:only_npm
call :build_npm
if errorlevel 1 goto :fail
goto :done

:only_bridges
call :build_bridges
if errorlevel 1 goto :fail
goto :done

:only_extension
call :build_extension
if errorlevel 1 goto :fail
goto :done

:build_runtime
call :build_cli
if errorlevel 1 goto :fail
call :collect_runtime
if errorlevel 1 goto :fail
call :write_readme
if errorlevel 1 goto :fail
call :write_checksums
if errorlevel 1 goto :fail
goto :done

:build_all
call :build_cli
if errorlevel 1 goto :fail
call :collect_runtime
if errorlevel 1 goto :fail
if /i "%SKIP_NPM%"=="1" (
    echo [npm] SKIPPED by SKIP_NPM=1
) else (
    call :build_npm
    if errorlevel 1 goto :fail
)
if /i "%SKIP_BRIDGES%"=="1" (
    echo [bridges] SKIPPED by SKIP_BRIDGES=1
) else (
    call :build_bridges
    if errorlevel 1 goto :fail
)
if /i "%SKIP_EXTENSION%"=="1" (
    echo [extension] SKIPPED by SKIP_EXTENSION=1
) else (
    call :build_extension
    if errorlevel 1 goto :fail
)
call :write_readme
if errorlevel 1 goto :fail
call :write_checksums
if errorlevel 1 goto :fail
goto :done

rem ----------------------------------------------------------------
rem  cli: coding-assistant.exe + cod.exe shim
rem ----------------------------------------------------------------
:build_cli
if defined CODING_ASSISTANT_PACKAGE_BIN goto :build_cli_prebuilt
echo [cli] cargo build --profile %PROFILE% --locked -p coding-assistant-cli ...
echo [cli] live output is also written to: %CLILOG%
powershell -NoProfile -Command "$log='%CLILOG%'; $enc=New-Object System.Text.UTF8Encoding($false); cargo build --profile %PROFILE% --locked -p coding-assistant-cli 2>&1 | ForEach-Object { if ($_.Exception) { $line = $_.Exception.Message } else { $line = [string]$_ }; Write-Host $line; [System.IO.File]::AppendAllText($log, $line + [Environment]::NewLine, $enc) }; exit $LASTEXITCODE"
if errorlevel 1 (
    call :step_failed "%CLILOG%" "cli cargo build"
    exit /b 1
)
set "BIN=target\%PROFILE%\coding-assistant.exe"
goto :build_cli_copy

:build_cli_prebuilt
set "BIN=%CODING_ASSISTANT_PACKAGE_BIN%"
echo [cli] using prebuilt binary: %BIN%

:build_cli_copy
if not exist "%BIN%" (
    echo [cli][ERROR] %BIN% not found >> "%CLILOG%"
    call :step_failed "%CLILOG%" "cli binary missing"
    exit /b 1
)
copy /y "%BIN%" "%OUT%\coding-assistant.exe" >nul
if errorlevel 1 (
    call :step_failed "%CLILOG%" "copy coding-assistant.exe"
    exit /b 1
)
copy /y "%BIN%" "%OUT%\cod.exe" >nul
if errorlevel 1 (
    call :step_failed "%CLILOG%" "copy cod.exe"
    exit /b 1
)
echo [cli] OK
exit /b 0

rem ----------------------------------------------------------------
rem  runtime metadata: docs, license, launchers, VERSION.txt
rem ----------------------------------------------------------------
:collect_runtime
set "VERSION="
for /f "tokens=2 delims== " %%i in ('findstr /B /C:"version = " Cargo.toml') do if not defined VERSION set "VERSION=%%~i"
if not defined VERSION set "VERSION=unknown"
set "GIT_SHA=unknown"
for /f %%i in ('git rev-parse --short HEAD 2^>nul') do set "GIT_SHA=%%i"

for %%f in (README.md LICENSE THIRD_PARTY_NOTICES.md CHANGELOG.md config.example.toml .env.example) do (
    if exist "%%f" copy /y "%%f" "%OUT%\%%f" >nul
)
if exist "scripts\installer\coding-assistant.bat" copy /y "scripts\installer\coding-assistant.bat" "%OUT%\coding-assistant.bat" >nul
if not exist "%OUT%\docs" mkdir "%OUT%\docs"
for %%f in (INSTALL.md RUNTIME_API.md WEB.md OPERATIONS_RUNBOOK.md CONFIGURATION.md PROVIDERS.md MCP.md SKILLS.md PLUGINS.md DOCKER.md) do (
    if exist "docs\%%f" copy /y "docs\%%f" "%OUT%\docs\%%f" >nul
)
if exist "scripts\ssp\templates\release-start.bat" copy /y "scripts\ssp\templates\release-start.bat" "%OUT%\start.bat" >nul
if exist "scripts\ssp\templates\release-stop.bat" copy /y "scripts\ssp\templates\release-stop.bat" "%OUT%\stop.bat" >nul
if not exist "%OUT%\start.bat" (
    echo [runtime][ERROR] scripts\ssp\templates\release-start.bat missing
    exit /b 1
)
if not exist "%OUT%\stop.bat" (
    echo [runtime][ERROR] scripts\ssp\templates\release-stop.bat missing
    exit /b 1
)

> "%OUT%\VERSION.txt" echo hello-coding-assistant
>> "%OUT%\VERSION.txt" echo version=%VERSION%
>> "%OUT%\VERSION.txt" echo profile=%PROFILE%
>> "%OUT%\VERSION.txt" echo packaged_at=%TS%
>> "%OUT%\VERSION.txt" echo git_commit=%GIT_SHA%

echo [runtime] docs + launchers OK
exit /b 0

rem ----------------------------------------------------------------
rem  README-package.txt (after all components are assembled)
rem ----------------------------------------------------------------
:write_readme
(
echo Coding Assistant package
echo.
echo   coding-assistant.exe  interactive TUI / CLI
echo   ca.exe      short command alias of coding-assistant.exe
echo   coding-assistant.bat  Windows Terminal launcher for coding-assistant.exe
echo   start.bat      start local Runtime API server on 127.0.0.1:7878
echo   stop.bat       stop Runtime API server recorded by .coding-assistant-server.pid
echo   docs           core documentation
if exist "%OUT%\npm\coding-assistant\package.json" echo   npm            npm wrapper + runtime SDK sources
if exist "%OUT%\integrations\feishu-bridge\package.json" echo   integrations   chat bridges with production dependencies
if exist "%OUT%\extension" echo   extension      VS Code extension VSIX
echo.
echo Try:
echo   coding-assistant.exe --help
echo   coding-assistant.exe web
echo   coding-assistant.exe app-server --http --host 127.0.0.1 --port 7878
echo.
echo start.bat reads .coding-assistant-runtime-token or generates one and writes
echo .coding-assistant-server.pid plus logs\server.log.
) > "%OUT%\README-package.txt"
exit /b 0

rem ----------------------------------------------------------------
rem  npm wrappers
rem ----------------------------------------------------------------
:build_npm
echo [npm] copy npm/coding-assistant + npm/runtime-sdk ...
if not exist "%OUT%\npm\coding-assistant" mkdir "%OUT%\npm\coding-assistant"
if not exist "%OUT%\npm\runtime-sdk" mkdir "%OUT%\npm\runtime-sdk"
robocopy "npm\coding-assistant" "%OUT%\npm\coding-assistant" /E /XD node_modules /NFL /NDL /NJH /NJS /NP >> "%NPMLOG%" 2>&1
if errorlevel 8 (
    call :step_failed "%NPMLOG%" "npm/coding-assistant copy"
    exit /b 1
)
robocopy "npm\runtime-sdk" "%OUT%\npm\runtime-sdk" /E /XD node_modules /NFL /NDL /NJH /NJS /NP >> "%NPMLOG%" 2>&1
if errorlevel 8 (
    call :step_failed "%NPMLOG%" "npm/runtime-sdk copy"
    exit /b 1
)
echo [npm] OK
exit /b 0

rem ----------------------------------------------------------------
rem  chat bridges (integrations/*-bridge)
rem ----------------------------------------------------------------
:build_bridges
if not exist "integrations" (
    echo [bridges] integrations directory not found - skipped
    >> "%BRLOG%" echo skipped: integrations directory not found
    exit /b 0
)
echo [bridges] copy integrations and install production dependencies ...
robocopy "integrations" "%OUT%\integrations" /E /XD node_modules /XF .env .env.local .env.development .env.production /NFL /NDL /NJH /NJS /NP >> "%BRLOG%" 2>&1
if errorlevel 8 (
    call :step_failed "%BRLOG%" "integrations copy"
    exit /b 1
)
for /d %%d in ("%OUT%\integrations\*-bridge") do (
    call :install_bridge "%%~fd" "%%~nxd"
    if errorlevel 1 exit /b 1
)
echo [bridges] OK
>> "%BRLOG%" echo finished=%DATE% %TIME%
exit /b 0

:install_bridge
set "BDIR=%~1"
set "BNAME=%~2"
echo [bridges] npm prod deps: %BNAME% ...
pushd "%BDIR%"
if exist "package-lock.json" (
    cmd /c npm ci --omit=dev --ignore-scripts --no-audit --no-fund >> "%BRLOG%" 2>&1
) else (
    cmd /c npm install --omit=dev --ignore-scripts --no-audit --no-fund >> "%BRLOG%" 2>&1
)
set "BR_RC=%ERRORLEVEL%"
popd
if not "%BR_RC%"=="0" (
    call :step_failed "%BRLOG%" "bridge %BNAME% dependency install"
    exit /b 1
)
exit /b 0

rem ----------------------------------------------------------------
rem  VS Code extension (compile + VSIX)
rem ----------------------------------------------------------------
:build_extension
if not exist "extensions\vscode\package.json" (
    echo [extension] extensions\vscode not found - skipped
    >> "%EXTLOG%" echo skipped: extensions\vscode not found
    exit /b 0
)
if not exist "extensions\vscode\node_modules" (
    echo [extension] npm ci ...
    pushd "extensions\vscode"
    cmd /c npm ci --no-audit --no-fund >> "%EXTLOG%" 2>&1
    if errorlevel 1 (
        popd
        call :step_failed "%EXTLOG%" "extension npm ci"
        exit /b 1
    )
    popd
)
echo [extension] npm run compile + package ...
pushd "extensions\vscode"
cmd /c npm run compile >> "%EXTLOG%" 2>&1
if errorlevel 1 (
    popd
    call :step_failed "%EXTLOG%" "extension compile"
    exit /b 1
)
cmd /c npm run package >> "%EXTLOG%" 2>&1
if errorlevel 1 (
    popd
    call :step_failed "%EXTLOG%" "extension vsix package"
    exit /b 1
)
popd
if not exist "extensions\vscode\*.vsix" (
    echo [extension][ERROR] VSIX not found under extensions\vscode >> "%EXTLOG%"
    call :step_failed "%EXTLOG%" "extension vsix missing"
    exit /b 1
)
if not exist "%OUT%\extension" mkdir "%OUT%\extension"
copy /y "extensions\vscode\*.vsix" "%OUT%\extension\" >nul
if errorlevel 1 (
    call :step_failed "%EXTLOG%" "extension vsix copy"
    exit /b 1
)
echo [extension] OK
exit /b 0

rem ----------------------------------------------------------------
rem  helpers
rem ----------------------------------------------------------------
:check_tools
if defined CODING_ASSISTANT_PACKAGE_BIN goto :check_tools_skip_cargo
where cargo >nul 2>&1
if errorlevel 1 (
    echo [package][ERROR] cargo not found in PATH
    exit /b 1
)
:check_tools_skip_cargo
if /i "%PART%"=="bridges" goto :check_node
if /i "%PART%"=="extension" goto :check_node
if /i "%PART%"=="all" goto :check_node
echo [package] cargo OK
exit /b 0

:check_node
where node >nul 2>&1
if errorlevel 1 (
    echo [package][ERROR] node not found in PATH
    exit /b 1
)
where npm >nul 2>&1
if errorlevel 1 (
    echo [package][ERROR] npm not found in PATH
    exit /b 1
)
echo [package] cargo / node / npm OK
exit /b 0

rem ----------------------------------------------------------------
rem  release gates: formatting check
rem ----------------------------------------------------------------
:run_gates
if /i "%SKIP_GATES%"=="1" (
    echo [gates] SKIPPED by SKIP_GATES=1
    >> "%GATELOG%" echo skipped by SKIP_GATES=1
    exit /b 0
)
echo [gates] cargo fmt --all -- --check ...
> "%GATELOG%" echo hello-coding-assistant package gates
cargo fmt --all -- --check >> "%GATELOG%" 2>&1
if errorlevel 1 (
    call :step_failed "%GATELOG%" "cargo fmt --check"
    exit /b 1
)
echo [gates] OK
exit /b 0

rem ----------------------------------------------------------------
rem  SHA256SUMS for the packaged tree
rem ----------------------------------------------------------------
:write_checksums
echo [package] writing SHA256SUMS ...
powershell -NoProfile -Command "$root=(Resolve-Path -LiteralPath '%OUT%').Path; $files=Get-ChildItem -LiteralPath $root -Recurse -File | Where-Object { $_.Name -ne 'SHA256SUMS' } | Sort-Object FullName; $lines=foreach($f in $files){ $rel=$f.FullName.Substring($root.Length+1).Replace('\','/'); $h=(Get-FileHash -LiteralPath $f.FullName -Algorithm SHA256).Hash.ToLowerInvariant(); '{0}  {1}' -f $h,$rel }; Set-Content -LiteralPath (Join-Path $root 'SHA256SUMS') -Value $lines -Encoding ascii" >> "%GATELOG%" 2>&1
if errorlevel 1 (
    call :step_failed "%GATELOG%" "SHA256SUMS"
    exit /b 1
)
if not exist "%OUT%\SHA256SUMS" (
    echo [package][ERROR] SHA256SUMS not written >> "%GATELOG%"
    call :step_failed "%GATELOG%" "SHA256SUMS missing"
    exit /b 1
)
echo [package] SHA256SUMS OK
exit /b 0

:step_failed
rem %1 = log file, %2 = stage
echo [package][ERROR] %2 failed.
if exist "%~1" (
    echo ---- tail: %~1 ----
    powershell -NoProfile -Command "Get-Content -LiteralPath '%~1' -Tail 25"
)
exit /b 1

:parse_args
if "%~1"=="" exit /b 0
if /i "%~1"=="-h" exit /b 2
if /i "%~1"=="--help" exit /b 2
if /i "%~1"=="/?" exit /b 2
if /i "%~1"=="-o" (
    if "%~2"=="" exit /b 1
    set "OUTROOT=%~2"
    shift
    shift
    goto :parse_args
)
if /i "%~1"=="--out" (
    if "%~2"=="" exit /b 1
    set "OUTROOT=%~2"
    shift
    shift
    goto :parse_args
)
set "PART=%~1"
shift
goto :parse_args

:usage
echo Usage: package-all.bat [target] [-o ^<output-root^>]
echo.
echo   target : all / runtime / cli / npm / bridges / extension   (default all)
echo            runtime   = cli + docs + release launchers + SHA256SUMS
echo            cli       = coding-assistant.exe + cod.exe only
echo            npm       = npm/coding-assistant + npm/runtime-sdk wrappers
echo            bridges   = integrations/* chat bridges with prod node_modules
echo            extension = VS Code extension compile + VSIX
echo   -o dir : output root, default ^<repo^>\release
echo   env    : CODING_ASSISTANT_PROFILE=release^|dist (default release)
echo            CODING_ASSISTANT_PACKAGE_BIN=prebuilt coding-assistant.exe (skips cargo build)
echo            SKIP_GATES=1 skips cargo fmt gate
echo            SKIP_NPM=1 skips npm wrappers (all)
echo            SKIP_BRIDGES=1 skips chat bridges (all)
echo            SKIP_EXTENSION=1 skips VS Code extension (all)
echo.
echo   all/runtime run gates and write SHA256SUMS
echo.
echo Examples:
echo   package-all.bat all
echo   package-all.bat runtime
echo   package-all.bat all -o "D:\packages"
echo   set CODING_ASSISTANT_PROFILE=dist ^&^& package-all.bat runtime
exit /b 0

:usage_error
call :usage
exit /b 2

:help_done
call :usage
exit /b 0

:done
>> "%OUT%\package-build.log" echo finished=%DATE% %TIME%
set "TOTAL_FILES=0"
for /r "%OUT%" %%f in (*) do set /a TOTAL_FILES+=1 >nul
>> "%OUT%\package-build.log" echo files=%TOTAL_FILES%
echo.
echo [package] done: %OUT%  (%TOTAL_FILES% files)
echo [package] build log: %OUT%\package-build.log
exit /b 0

:fail_root
echo [package][ERROR] cannot use repository root or output directory: %ROOT%
exit /b 1

:fail
echo [package][ERROR] packaging failed. Logs: %LOGDIR%\package-%TS%-*.log
exit /b 1
