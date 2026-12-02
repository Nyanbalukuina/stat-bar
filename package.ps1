[CmdletBinding()]
param([switch]$Offline)

$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath $PSScriptRoot
try {
    $commonOptions = @('--locked')
    if ($Offline) { $commonOptions += '--offline' }
    $metadataJson = & cargo metadata --format-version 1 @commonOptions
    if ($LASTEXITCODE -ne 0) { throw 'Unable to read Cargo package metadata.' }
    $metadata = $metadataJson | ConvertFrom-Json

    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $project = $metadata.packages | Where-Object name -EQ 'statbar' | Select-Object -First 1
    $distribution = "StatBar-$($project.version)-windows-x64"
    $dist = Join-Path $PSScriptRoot 'dist'
    New-Item -ItemType Directory -Path $dist -Force | Out-Null
    $outputPath = Join-Path $dist "$distribution.exe"
    $temporaryPath = "$outputPath.$PID.tmp"
    $licenseArchive = Join-Path $dist "StatBar-licenses.$PID.tmp"
    function Add-File($archive, [string]$path, [string]$entry) {
        $file = (Resolve-Path -LiteralPath $path).ProviderPath
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
            $archive, $file, $entry, [IO.Compression.CompressionLevel]::Optimal
        ) | Out-Null
    }

    try {
        $archive = [IO.Compression.ZipFile]::Open($licenseArchive, [IO.Compression.ZipArchiveMode]::Create)
        try {
            foreach ($dependency in $metadata.packages | Where-Object source) {
                $root = Split-Path -Parent $dependency.manifest_path
                $notices = Get-ChildItem -LiteralPath $root -File | Where-Object Name -Match '^(licen[cs]e|copying|notice|copyright)'
                if (-not $notices) { throw "Missing license text for $($dependency.name) $($dependency.version)." }
                foreach ($notice in $notices) {
                    Add-File $archive $notice.FullName "licenses/crates/$($dependency.name)-$($dependency.version)/$($notice.Name)"
                }
            }
            $rustRoot = & rustc --print sysroot
            if ($LASTEXITCODE -ne 0) { throw 'Unable to locate the Rust toolchain.' }
            $rustDocs = Join-Path $rustRoot 'share\doc\rust'
            foreach ($notice in @('COPYRIGHT-library.html', 'COPYRIGHT.html')) {
                $file = Join-Path $rustDocs $notice
                if (Test-Path -LiteralPath $file -PathType Leaf) { Add-File $archive $file "licenses/Rust/$notice" }
            }
        } finally {
            $archive.Dispose()
        }
        $previousLicenses = $env:STATBAR_LICENSE_ARCHIVE
        try {
            $env:STATBAR_LICENSE_ARCHIVE = $licenseArchive
            & cargo build --release @commonOptions
            if ($LASTEXITCODE -ne 0) { throw 'Cargo release build failed.' }
        } finally {
            $env:STATBAR_LICENSE_ARCHIVE = $previousLicenses
        }
        Copy-Item -LiteralPath (Join-Path $metadata.target_directory 'release\StatBar.exe') -Destination $temporaryPath
        Move-Item -LiteralPath $temporaryPath -Destination $outputPath -Force
    } finally {
        if (Test-Path -LiteralPath $temporaryPath) { Remove-Item -LiteralPath $temporaryPath }
        if (Test-Path -LiteralPath $licenseArchive) { Remove-Item -LiteralPath $licenseArchive }
    }
    Get-Item -LiteralPath $outputPath | Select-Object FullName, Length
} finally {
    Pop-Location
}

