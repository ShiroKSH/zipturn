# Run in PowerShell 7 from a Windows x64 checkout.
[CmdletBinding()]
param([string]$Destination = (Join-Path $PSScriptRoot '..\dist'))

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$destinationPath = [System.IO.Path]::GetFullPath($Destination)
$previousFlags = $env:CARGO_ENCODED_RUSTFLAGS
Push-Location (Join-Path $PSScriptRoot '..')
try {
    $metadata = cargo metadata --format-version 1 --no-deps --locked | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw 'Cannot read workspace metadata' }
    $version = $metadata.packages[0].version
    $targetRoot = [System.IO.Path]::GetFullPath($metadata.target_directory)
    $names = @('Zipturn.exe', "Zipturn-$version-windows-x64.zip", 'SHA256SUMS.txt')
    foreach ($name in $names) {
        if (Test-Path -LiteralPath (Join-Path $destinationPath $name)) {
            throw "Choose a fresh destination. $name already exists."
        }
    }

    $env:CARGO_ENCODED_RUSTFLAGS = @(
        "--remap-path-prefix=$HOME=/home"
        "--remap-path-prefix=$($HOME.Replace('\','/'))=/home"
        "--remap-path-prefix=$($PWD.Path)=/source"
        "--remap-path-prefix=$targetRoot=/build"
        "--remap-path-prefix=$($targetRoot.Replace('\','/'))=/build"
        '-C'
        'link-arg=/PDBALTPATH:%_PDB%'
    ) -join [char]31

    cargo rustc --release --locked --bin zipturn -- -C codegen-units=1
    if ($LASTEXITCODE -ne 0) { throw 'Release build failed' }
    $binary = Join-Path $targetRoot 'release\zipturn.exe'
    if ((Get-Item -LiteralPath $binary).VersionInfo.ProductVersion -ne $version) {
        throw 'Windows product version differs from Cargo.toml'
    }

    $bytes = [System.IO.File]::ReadAllBytes($binary)
    $text = [System.Text.Encoding]::UTF8.GetString($bytes)
    $wide = [System.Text.Encoding]::Unicode.GetString($bytes)
    foreach ($path in @($HOME, $PWD.Path, $targetRoot)) {
        foreach ($candidate in @($path, $path.Replace('\','/'))) {
            if ($text.Contains($candidate) -or $wide.Contains($candidate)) {
                throw 'A local build path remains in the binary'
            }
        }
    }

    [System.IO.Directory]::CreateDirectory($destinationPath) | Out-Null
    $exe = Join-Path $destinationPath $names[0]
    [System.IO.File]::Copy($binary, $exe, $false)
    $archive = Join-Path $destinationPath $names[1]
    Compress-Archive -LiteralPath @($exe, 'LICENSE', 'THIRD_PARTY_NOTICES.txt') -DestinationPath $archive
    $digests = foreach ($asset in @($exe, $archive)) {
        $digest = (Get-FileHash -LiteralPath $asset -Algorithm SHA256).Hash.ToLowerInvariant()
        "$digest  $([System.IO.Path]::GetFileName($asset))"
    }
    [System.IO.File]::WriteAllText((Join-Path $destinationPath $names[2]), ($digests -join [char]10) + [char]10)
    $digests
}
finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $previousFlags
    Pop-Location
}
