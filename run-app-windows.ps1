# Build and run KubeSpark as a staged Windows application.
#
# Usage:
#   .\run-app-windows.ps1 [debug|release] [-NoRun]
#
# The executable is written to dist\windows\<mode>\KubeSpark\KubeSpark.exe.
# The icon and product metadata are embedded by build.rs.
[CmdletBinding()]
param(
    [Parameter(Position = 0)]
    [ValidateSet("debug", "release")]
    [string]$Mode = "debug",

    [switch]$NoRun
)

$ErrorActionPreference = "Stop"
Set-Location -LiteralPath $PSScriptRoot

if (-not $IsWindows -and $env:OS -ne "Windows_NT") {
    throw "run-app-windows.ps1 must run on Windows."
}

if ($Mode -eq "release") {
    cargo build --release --locked
    $target = Join-Path $PSScriptRoot "target\release\kubespark.exe"
} else {
    cargo build --locked
    $target = Join-Path $PSScriptRoot "target\debug\kubespark.exe"
}

if (-not (Test-Path -LiteralPath $target)) {
    throw "Build did not produce $target"
}

$appDir = Join-Path $PSScriptRoot "dist\windows\$Mode\KubeSpark"
if (Test-Path -LiteralPath $appDir) {
    Remove-Item -LiteralPath $appDir -Recurse -Force
}
New-Item -ItemType Directory -Path $appDir -Force | Out-Null

$exe = Join-Path $appDir "KubeSpark.exe"
Copy-Item -LiteralPath $target -Destination $exe
Copy-Item -LiteralPath (Join-Path $PSScriptRoot "assets\app-icon\kubespark.ico") -Destination $appDir
Copy-Item -LiteralPath (Join-Path $PSScriptRoot "README.md") -Destination $appDir

Write-Host "Built $exe ($Mode)"

if (-not $NoRun) {
    Write-Host "Launching $exe"
    & $exe
    exit $LASTEXITCODE
}
