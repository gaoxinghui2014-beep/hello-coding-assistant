# Shared delivery-tree helpers for build-delivery.ps1 and smoke-delivery.ps1.
function Get-RepoRoot {
    return (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
}

function Resolve-DeliveryRoot([string]$Root) {
    if ([System.IO.Path]::IsPathRooted($Root)) {
        return [System.IO.Path]::GetFullPath($Root)
    }
    return [System.IO.Path]::GetFullPath((Join-Path (Get-RepoRoot) $Root))
}

function Get-FileSha256([string]$Path) {
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Get-DeliveryManifest([string]$DeliveryRoot) {
    $path = Join-Path $DeliveryRoot 'manifest.json'
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        throw "manifest.json not found under $DeliveryRoot"
    }
    return (Get-Content -LiteralPath $path -Raw -Encoding UTF8 | ConvertFrom-Json)
}

function Get-DeliveryProblems([string]$DeliveryRoot, $Manifest) {
    $problems = @()
    foreach ($file in @($Manifest.files)) {
        $path = [System.IO.Path]::Combine($DeliveryRoot, $file.path)
        if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
            $problems += "missing file: $($file.path)"
            continue
        }
        if ((Get-Item -LiteralPath $path).Length -ne $file.bytes) {
            $problems += "size mismatch: $($file.path)"
            continue
        }
        if ((Get-FileSha256 $path) -ne $file.sha256) {
            $problems += "sha256 mismatch: $($file.path)"
        }
    }
    foreach ($directory in @($Manifest.directories)) {
        if (-not (Test-Path -LiteralPath ([System.IO.Path]::Combine($DeliveryRoot, $directory)) -PathType Container)) {
            $problems += "missing directory: $directory"
        }
    }
    return ,$problems
}

function Write-Utf8NoBom([string]$Path, [string]$Text) {
    [System.IO.File]::WriteAllText($Path, $Text, (New-Object System.Text.UTF8Encoding($false)))
}

function Invoke-Native([string]$Executable, [string[]]$ArgumentList) {
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        & $Executable @ArgumentList
        $code = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previous
    }
    if ($code -ne 0) {
        throw "$Executable $($ArgumentList -join ' ') failed with exit code $code"
    }
}
