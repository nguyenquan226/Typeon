# Idempotent dev-environment setup for Windows. Installs only what is missing.
# Visual Studio Build Tools needs admin rights (UAC prompt).
$ErrorActionPreference = 'Stop'

function Test-Cmd($name) { [bool](Get-Command $name -ErrorAction SilentlyContinue) }

function Install-Winget($id, $extra = @()) {
    winget install --id $id -e --accept-package-agreements --accept-source-agreements @extra
    if ($LASTEXITCODE -ne 0) { throw "winget install failed for $id (exit $LASTEXITCODE)" }
}

$cargoBin = Join-Path $env:USERPROFILE '.cargo\bin'
if (Test-Path $cargoBin) { $env:PATH = "$cargoBin;$env:PATH" }

if (-not (Test-Cmd winget)) { throw 'winget is required (App Installer from the Microsoft Store).' }

if (-not (Test-Cmd git)) { Install-Winget 'Git.Git' }

$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$hasMsvc = (Test-Path $vswhere) -and
    [bool](& $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath)
if (-not $hasMsvc) {
    Install-Winget 'Microsoft.VisualStudio.BuildTools' @(
        '--override',
        '--passive --wait --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended')
}

if (-not (Test-Path (Join-Path $cargoBin 'rustup.exe')) -and -not (Test-Cmd rustup)) {
    Install-Winget 'Rustlang.Rustup'
    if (Test-Path $cargoBin) { $env:PATH = "$cargoBin;$env:PATH" }
}

# rust-toolchain.toml pins the exact version; installing from inside the repo picks it up.
Push-Location (Join-Path $PSScriptRoot '..')
try {
    rustup set default-host x86_64-pc-windows-msvc
    rustup toolchain install --profile minimal -c rustfmt -c clippy
    if ($LASTEXITCODE -ne 0) { throw 'rustup toolchain install failed' }
} finally { Pop-Location }

if (-not (Test-Cmd cargo-deny)) { cargo install cargo-deny --locked }

if (Test-Cmd code) {
    if (-not ((code --list-extensions) -contains 'rust-lang.rust-analyzer')) {
        code --install-extension rust-lang.rust-analyzer
    }
}

Write-Host 'Setup complete. Restart the terminal if the PATH was changed.'
