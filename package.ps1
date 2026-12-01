[CmdletBinding()]
param([string]$PresentMonPath, [switch]$Offline)

$ErrorActionPreference = 'Stop'
$presentMonVersion = '2.6.0'
$presentMonFile = "PresentMon-$presentMonVersion-x64.exe"
$expectedHash = 'B2A706BC6AD475749E3B7E3409263AA1E6906D45BDCF993F6DBC0F660188F1AF'

if ($PresentMonPath) {
    $PresentMonPath = (Resolve-Path -LiteralPath $PresentMonPath).ProviderPath
}
Push-Location -LiteralPath $PSScriptRoot
try {
    $commonOptions = @('--locked')
    if ($Offline) { $commonOptions += '--offline' }
    & cargo build --release @commonOptions
    if ($LASTEXITCODE -ne 0) { throw 'Cargo release build failed.' }
    $metadataJson = & cargo metadata --format-version 1 @commonOptions
    if ($LASTEXITCODE -ne 0) { throw 'Unable to read Cargo package metadata.' }
    $metadata = $metadataJson | ConvertFrom-Json

    if (-not $PresentMonPath) {
        $PresentMonPath = Join-Path $PSScriptRoot "tools\$presentMonFile"
    }
    if (-not (Test-Path -LiteralPath $PresentMonPath -PathType Leaf)) {
        if ($Offline) { throw "PresentMon executable not found at $PresentMonPath" }
        New-Item -ItemType Directory -Path (Split-Path -Parent $PresentMonPath) -Force | Out-Null
        $download = "$PresentMonPath.$PID.download"
        try {
            $url = "https://github.com/GameTechDev/PresentMon/releases/download/v$presentMonVersion/$presentMonFile"
            Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $download
            if ((Get-FileHash -LiteralPath $download).Hash -ne $expectedHash) { throw 'PresentMon checksum mismatch.' }
            Move-Item -LiteralPath $download -Destination $PresentMonPath
        } finally {
            if (Test-Path -LiteralPath $download) { Remove-Item -LiteralPath $download }
        }
    }
    if ((Get-FileHash -LiteralPath $PresentMonPath).Hash -ne $expectedHash) { throw 'PresentMon checksum mismatch.' }

    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $project = $metadata.packages | Where-Object name -EQ 'statbar' | Select-Object -First 1
    $distribution = "StatBar-$($project.version)-windows-x64"
    $dist = Join-Path $PSScriptRoot 'dist'
    New-Item -ItemType Directory -Path $dist -Force | Out-Null
    $archivePath = Join-Path $dist "$distribution.zip"
    $temporaryPath = "$archivePath.$PID.tmp"
    function Add-File($archive, [string]$path, [string]$entry) {
        $file = (Resolve-Path -LiteralPath $path).ProviderPath
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
            $archive, $file, "$distribution/$entry", [IO.Compression.CompressionLevel]::Optimal
        ) | Out-Null
    }

    try {
        $archive = [IO.Compression.ZipFile]::Open($temporaryPath, [IO.Compression.ZipArchiveMode]::Create)
        try {
            Add-File $archive (Join-Path $metadata.target_directory 'release\StatBar.exe') 'StatBar.exe'
            Add-File $archive $PresentMonPath 'PresentMon.exe'
            Add-File $archive 'README.md' 'README.md'
            foreach ($notice in @('LICENSE.txt', 'THIRD_PARTY.txt')) {
                Add-File $archive (Join-Path 'licenses\PresentMon' $notice) "licenses/PresentMon/$notice"
            }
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
        Move-Item -LiteralPath $temporaryPath -Destination $archivePath -Force
    } finally {
        if (Test-Path -LiteralPath $temporaryPath) { Remove-Item -LiteralPath $temporaryPath }
    }
    Get-Item -LiteralPath $archivePath | Select-Object FullName, Length
} finally {
    Pop-Location
}

