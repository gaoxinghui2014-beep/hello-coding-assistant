# Import state written by the previous product name into a Coding Assistant home.
#
# Copies the files of -From into -To (default: $env:CODING_ASSISTANT_HOME, or
# ~/.coding-assistant), leaving the source untouched. Existing destinations are
# skipped unless -Force is given. On the way, .env keys starting with
# CODEWHALE_ are renamed to CODING_ASSISTANT_ and config.toml provider names
# (codewhale, cw-api) become their coding-assistant / ca-api forms.
#
#   powershell -NoProfile -File scripts/import-state.ps1 -From "$HOME\.codewhale"
#   powershell -NoProfile -File scripts/import-state.ps1 -From "$HOME\.codewhale" -WhatIf
param(
    [Parameter(Mandatory = $true)][string]$From,
    [string]$To = '',
    [switch]$Force,
    [switch]$WhatIf
)
$ErrorActionPreference = 'Stop'

if (-not (Test-Path -LiteralPath $From -PathType Container)) {
    Write-Host "Not a directory: $From"
    exit 1
}
$source = (Resolve-Path -LiteralPath $From).Path
if (-not $To) {
    if ($env:CODING_ASSISTANT_HOME) {
        $To = $env:CODING_ASSISTANT_HOME
    } else {
        $To = Join-Path $HOME '.coding-assistant'
    }
}
$target = [System.IO.Path]::GetFullPath($To)
if ($source.TrimEnd('\', '/').Equals($target.TrimEnd('\', '/'), [System.StringComparison]::OrdinalIgnoreCase)) {
    Write-Host "Source and destination are the same directory: $source"
    exit 1
}

function Convert-EnvContent([string]$text) {
    return [System.Text.RegularExpressions.Regex]::Replace(
        $text,
        '(?m)^(\s*(?:export\s+)?)CODEWHALE_',
        '${1}CODING_ASSISTANT_'
    )
}

function Convert-ConfigContent([string]$text) {
    $text = [System.Text.RegularExpressions.Regex]::Replace(
        $text,
        '(?im)^\[providers\.(?:codewhale|codewhale-api|codewhale_api|codewhale-cloud|cw-api|cw_api)\]',
        '[providers.coding-assistant]'
    )
    $text = [System.Text.RegularExpressions.Regex]::Replace($text, '(?i)\bcw[-_]api\b', 'ca-api')
    $text = [System.Text.RegularExpressions.Regex]::Replace($text, '(?i)\bcodewhale[-_]cloud\b', 'coding-assistant-cloud')
    $text = [System.Text.RegularExpressions.Regex]::Replace($text, '(?i)\bcodewhale\b', 'coding-assistant')
    return $text
}

$copied = 0
$skipped = 0
$rewritten = 0
$files = Get-ChildItem -LiteralPath $source -Recurse -File -Force
foreach ($file in $files) {
    $relative = $file.FullName.Substring($source.Length).TrimStart('\', '/')
    $destination = Join-Path $target $relative
    if ((Test-Path -LiteralPath $destination) -and -not $Force) {
        Write-Host "  skip    $relative (already exists)"
        $skipped++
        continue
    }
    $name = $file.Name
    $isEnv = $name -eq '.env' -or $name.EndsWith('.env')
    $isConfig = $name -eq 'config.toml'
    if ($WhatIf) {
        $note = ''
        if ($isEnv -or $isConfig) { $note = ' (keys rewritten)' }
        Write-Host "  would copy $relative$note"
        $copied++
        continue
    }
    $parent = Split-Path -Parent $destination
    if ($parent -and -not (Test-Path -LiteralPath $parent)) {
        New-Item -ItemType Directory -Path $parent -Force | Out-Null
    }
    if ($isEnv -or $isConfig) {
        $text = [System.IO.File]::ReadAllText($file.FullName)
        $new = if ($isEnv) { Convert-EnvContent $text } else { Convert-ConfigContent $text }
        if ($new -ne $text) {
            $rewritten++
            [System.IO.File]::WriteAllText($destination, $new, [System.Text.UTF8Encoding]::new($false))
            Write-Host "  copy    $relative (keys rewritten)"
        } else {
            Copy-Item -LiteralPath $file.FullName -Destination $destination -Force
            Write-Host "  copy    $relative"
        }
    } else {
        Copy-Item -LiteralPath $file.FullName -Destination $destination -Force
        Write-Host "  copy    $relative"
    }
    $copied++
}

$verb = if ($WhatIf) { 'Would import' } else { 'Imported' }
Write-Host "$verb $copied file(s) from $source to $target; skipped $skipped; rewrote $rewritten."
Write-Host 'The source directory was not changed. Check the result with `coding-assistant doctor`.'
