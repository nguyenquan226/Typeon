param(
    [Parameter(Mandatory = $true)][string]$Version,
    [switch]$SkipChecks,
    [switch]$AllowDirty
)

$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
Push-Location $repoRoot
try {
    if ($env:CARGO_TARGET_DIR) { throw 'Unset CARGO_TARGET_DIR before packaging.' }
    if ($Version -cnotmatch '^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-((0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*)(\.(0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*))*))?$' -or $Version -match '[\r\n]') {
        throw 'Version must be a v-prefixed SemVer without build metadata.'
    }
    $status = git status --porcelain
    if ($LASTEXITCODE -ne 0) { throw 'git status failed.' }
    if ($status -and -not $AllowDirty) {
        throw 'Working tree is dirty. Commit first or pass -AllowDirty for a local pre-commit candidate.'
    }
    if ($AllowDirty) { Write-Warning '[WARN] AllowDirty enabled: local pre-commit candidate.' }
    if ($SkipChecks) { Write-Warning '[WARN] SkipChecks enabled: release gates skipped.' }

    $expectedVersion = $Version.Substring(1)
    $manifest = Get-Content -LiteralPath 'Cargo.toml' -Raw
    $package = [regex]::Match($manifest, '(?ms)^\[workspace\.package\]\s*\r?\n(.*?)(?=^\[|\z)').Groups[1].Value
    $dependencies = [regex]::Match($manifest, '(?ms)^\[workspace\.dependencies\]\s*\r?\n(.*?)(?=^\[|\z)').Groups[1].Value
    $escapedVersion = [regex]::Escape($expectedVersion)
    if ($package -cnotmatch "(?m)^\s*version\s*=\s*`"$escapedVersion`"\s*$") {
        throw 'Workspace package version mismatch.'
    }
    $internalDeps = @('ime-engine', 'ime-core', 'ime-config', 'ime-platform-windows')
    foreach ($dep in $internalDeps) {
        if ($dependencies -cnotmatch "(?m)^\s*$dep\s*=\s*\{[^\r\n}]*\bversion\s*=\s*`"$escapedVersion`"") {
            throw "Workspace dependency version mismatch: $dep"
        }
    }
    $metadataJson = cargo metadata --no-deps --format-version 1 --locked
    if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed.' }
    $metadata = ($metadataJson -join "`n") | ConvertFrom-Json
    foreach ($name in ($internalDeps + @('ime-ffi', 'ime-app'))) {
        $packages = @($metadata.packages | Where-Object { $_.name -ceq $name -and $_.id -cin $metadata.workspace_members })
        if ($packages.Count -ne 1 -or $packages[0].version -cne $expectedVersion) {
            throw "Workspace member version mismatch: $name"
        }
    }
    $targets = rustup target list --installed
    if ($LASTEXITCODE -ne 0) { throw 'rustup target list failed.' }
    if ($targets -notcontains 'x86_64-pc-windows-msvc') { throw 'Install target x86_64-pc-windows-msvc first.' }
    if (-not $SkipChecks) {
        cargo fmt --all --check
        if ($LASTEXITCODE -ne 0) { throw 'cargo fmt failed.' }
        cargo clippy --workspace --all-targets --locked -- -D warnings
        if ($LASTEXITCODE -ne 0) { throw 'cargo clippy failed.' }
        cargo test --workspace --locked
        if ($LASTEXITCODE -ne 0) { throw 'cargo test failed.' }
        cargo deny check
        if ($LASTEXITCODE -ne 0) { throw 'cargo deny failed.' }
    }
    cargo build --release --locked -p ime-app --target x86_64-pc-windows-msvc
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed.' }
    $exeSrc = Join-Path $repoRoot 'target\x86_64-pc-windows-msvc\release\typeon.exe'
    if (-not (Test-Path -LiteralPath $exeSrc -PathType Leaf) -or (Get-Item -LiteralPath $exeSrc).Length -le 0) {
        throw 'Release executable is missing or empty.'
    }
    $distRoot = Join-Path $repoRoot 'dist'
    New-Item -ItemType Directory -Path $distRoot -Force | Out-Null
    $runId = [System.Guid]::NewGuid().ToString('N')
    $stageRoot = Join-Path $distRoot ".stage-$Version-$runId"
    $bundleDir = Join-Path $stageRoot 'bundle'
    $outStage = Join-Path $stageRoot 'out'
    $finalDir = Join-Path $distRoot $Version
    $backupDir = Join-Path $distRoot ".backup-$Version-$runId"
    try {
        New-Item -ItemType Directory -Path $bundleDir, $outStage | Out-Null
        Copy-Item -LiteralPath $exeSrc -Destination $bundleDir
        $files = @('README.md', 'LICENSE-MIT', 'LICENSE-APACHE', 'config.example.toml')
        foreach ($file in $files) {
            Copy-Item -LiteralPath (Join-Path $repoRoot $file) -Destination $bundleDir
        }
        $zipName = "typeon-$Version-x86_64-pc-windows-msvc.zip"
        $zipStage = Join-Path $outStage $zipName
        Compress-Archive -Path (Join-Path $bundleDir '*') -DestinationPath $zipStage -CompressionLevel Optimal
        $exeStage = Join-Path $outStage 'typeon.exe'
        Copy-Item -LiteralPath $exeSrc -Destination $exeStage
        $zipHash = (Get-FileHash -LiteralPath $zipStage -Algorithm SHA256).Hash.ToLowerInvariant()
        $exeHash = (Get-FileHash -LiteralPath $exeStage -Algorithm SHA256).Hash.ToLowerInvariant()
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $archive = [System.IO.Compression.ZipFile]::OpenRead($zipStage)
        try {
            $expected = $files + @('typeon.exe')
            $seen = @()
            foreach ($entry in $archive.Entries) {
                if ($entry.FullName -match '[/\\]' -or $entry.FullName -cnotin $expected -or $entry.FullName -cin $seen -or $entry.Length -le 0) {
                    throw "Unexpected or empty ZIP entry: $($entry.FullName)"
                }
                $seen += $entry.FullName
                $stream = $entry.Open()
                try {
                    $sha = [System.Security.Cryptography.SHA256]::Create()
                    try {
                        $hash = [BitConverter]::ToString($sha.ComputeHash($stream)).Replace('-', '').ToLowerInvariant()
                        if ($entry.FullName -ceq 'typeon.exe' -and $hash -cne $exeHash) {
                            throw 'ZIP executable hash mismatch.'
                        }
                    } finally { $sha.Dispose() }
                } finally { $stream.Dispose() }
            }
            if ($seen.Count -ne $expected.Count) { throw 'ZIP entries are missing.' }
        } finally { $archive.Dispose() }
        $sumsStage = Join-Path $outStage 'SHA256SUMS.txt'
        [System.IO.File]::WriteAllText($sumsStage, "$zipHash  $zipName`n$exeHash  typeon.exe`n", [System.Text.UTF8Encoding]::new($false))
        $backedUp = $false
        $promoted = $false
        try {
            if (Test-Path -LiteralPath $finalDir) {
                [System.IO.Directory]::Move($finalDir, $backupDir)
                $backedUp = $true
            }
            [System.IO.Directory]::Move($outStage, $finalDir)
            $promoted = $true
        } catch {
            if (-not $promoted -and $backedUp -and (Test-Path -LiteralPath $backupDir) -and -not (Test-Path -LiteralPath $finalDir)) {
                [System.IO.Directory]::Move($backupDir, $finalDir)
            }
            throw
        }
        if ($backedUp) { Remove-Item -LiteralPath $backupDir -Recurse -Force }
        Get-ChildItem -LiteralPath $finalDir | ForEach-Object {
            Write-Host "$($_.FullName) ($($_.Length) bytes)"
        }
        Get-Content -LiteralPath (Join-Path $finalDir 'SHA256SUMS.txt')
    } finally {
        if (Test-Path -LiteralPath $stageRoot) { Remove-Item -LiteralPath $stageRoot -Recurse -Force }
    }
} finally {
    Pop-Location
}
