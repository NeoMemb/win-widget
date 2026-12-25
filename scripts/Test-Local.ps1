<#
.SYNOPSIS
    Local QA harness for DeskTiles.

.DESCRIPTION
    Wraps the checks from CONTRIBUTING.md and adds an isolated settings profile so
    you can exercise first-run behaviour without touching your real widgets.

    Settings live in %LOCALAPPDATA%\DeskTiles, so this script overrides
    LOCALAPPDATA for the launched process only. DeskTiles enforces one instance
    per Windows session (mutex Local\DeskTiles.Clock), so an already running copy
    must be closed first. Use -Force to let the script close it.

.EXAMPLE
    .\scripts\Test-Local.ps1 -Check

.EXAMPLE
    .\scripts\Test-Local.ps1 -Build -Run -Force

.EXAMPLE
    .\scripts\Test-Local.ps1 -All
#>
[CmdletBinding()]
param(
    [switch]$Check,
    [switch]$Build,
    [switch]$Release,
    [switch]$Run,
    [switch]$Reset,
    [switch]$Stop,
    [switch]$Installer,
    [switch]$All,
    [switch]$Force,
    [string]$Profile = (Join-Path $env:TEMP 'DeskTiles-qa\profile')
)

# Cargo writes progress to stderr; with 'Stop' PowerShell would treat that as a
# fatal NativeCommandError. Failures are detected through $LASTEXITCODE instead.
$ErrorActionPreference = 'Continue'
$root = Split-Path -Parent $PSScriptRoot
$exeName = if ($Release) { 'target\release\desktiles.exe' } else { 'target\debug\desktiles.exe' }
$exe = Join-Path $root $exeName

function Write-Step([string]$Text) {
    Write-Host "==> $Text" -ForegroundColor Cyan
}

function Assert-Exit([string]$Label, [int]$Code = $LASTEXITCODE) {
    if ($Code -ne 0) { throw "$Label failed (exit $Code)" }
}

function Invoke-Native([string]$Label, [string]$Exe, [string[]]$Arguments) {
    Write-Step "$Label"
    & $Exe @Arguments 2>&1 | ForEach-Object { Write-Host $_ }
    Assert-Exit $Label
}

function Stop-DeskTiles {
    $procs = @(Get-Process desktiles -ErrorAction SilentlyContinue)
    if ($procs.Count -eq 0) { return }
    if (-not $Force) {
        $ids = ($procs | ForEach-Object Id) -join ', '
        throw "DeskTiles is running (PID $ids). Close it from a widget's right-click menu, or re-run with -Force."
    }
    Write-Step "Closing running DeskTiles (PID $(($procs | ForEach-Object Id) -join ', '))"
    $procs | Stop-Process -Force
    Start-Sleep -Milliseconds 750
}

Push-Location $root
try {
    if ($All) { $Check = $true; $Build = $true; $Run = $true }
    if (-not ($Check -or $Build -or $Run -or $Reset -or $Stop -or $Installer)) {
        $Check = $true
    }

    if ($Stop) {
        $Force = $true
        Stop-DeskTiles
    }

    if ($Reset) {
        Write-Step "Resetting isolated profile $Profile"
        if (Test-Path $Profile) { Remove-Item $Profile -Recurse -Force }
        New-Item -ItemType Directory -Path $Profile -Force | Out-Null
    }

    if ($Check) {
        Invoke-Native 'Formatting: cargo fmt --all -- --check' 'cargo' @('fmt', '--all', '--', '--check')
        Invoke-Native 'Lints: cargo clippy --locked --all-targets -- -D warnings' 'cargo' @('clippy', '--locked', '--all-targets', '--', '-D', 'warnings')
        Invoke-Native 'Tests: cargo test --locked' 'cargo' @('test', '--locked')
    }

    if ($Build) {
        if ($Release) {
            Invoke-Native "Building release binary" 'cargo' @('build', '--locked', '--release')
        } else {
            Invoke-Native "Building debug binary" 'cargo' @('build')
        }
    }

    if ($Run) {
        if (-not (Test-Path $exe)) { throw "Missing $exe. Run this script with -Build first." }
        if (-not (Test-Path $Profile)) { New-Item -ItemType Directory -Path $Profile -Force | Out-Null }
        Stop-DeskTiles

        Write-Step "Launching $exe with isolated profile $Profile"
        $env:LOCALAPPDATA = $Profile
        $process = Start-Process -FilePath $exe -PassThru
        Start-Sleep -Seconds 4
        if ($process.HasExited) { throw "desktiles exited immediately (code $($process.ExitCode))" }
        Write-Host "DeskTiles running: PID $($process.Id)" -ForegroundColor Green
        Write-Host "Settings written to: $Profile\DeskTiles" -ForegroundColor Green
        Write-Host 'Close it from a widget right-click menu, or run: .\scripts\Test-Local.ps1 -Stop' -ForegroundColor DarkGray
    }

    if ($Installer) {
        $makensis = Join-Path ${env:ProgramFiles(x86)} 'NSIS\makensis.exe'
        if (-not (Test-Path $makensis)) {
            throw 'NSIS not found. Install it with: winget install NSIS.NSIS   (or choco install nsis --version 3.11)'
        }
        if (-not (Test-Path (Join-Path $root 'target\release\desktiles.exe'))) {
            throw 'Release binary missing. Run: .\scripts\Test-Local.ps1 -Build -Release'
        }
        Invoke-Native 'Building NSIS installer' $makensis @((Join-Path $root 'installer\DeskTiles.nsi'))
        Write-Host "Installer: installer\DeskTiles-Windows-x64-Setup.exe" -ForegroundColor Green
    }
}
finally {
    Pop-Location
}
