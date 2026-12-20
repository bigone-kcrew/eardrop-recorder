$ErrorActionPreference = 'Stop'
$folder = $env:EARDROP_ESPTOOL_WORK
$file = Join-Path $folder 'esptool.zip'
$url = 'https://github.com/espressif/esptool/releases/download/v4.9.1/esptool-v4.9.1-windows-amd64.zip'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$ProgressPreference = 'SilentlyContinue'
Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $file -MaximumRedirection 5 -TimeoutSec 180
if ((Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash -ne '6d3d08187e21af57c6f2ba4ebbed9f1b53240d271a506ab888ddd0f5bfa8eaf7') {
    throw 'Invalid esptool archive digest'
}
Add-Type -AssemblyName System.IO.Compression.FileSystem
$archive = [System.IO.Compression.ZipFile]::OpenRead($file)
try {
    $entry = $archive.GetEntry('esptool-windows-amd64/esptool.exe')
    if (-not $entry) { throw 'esptool missing from archive' }
    [System.IO.Compression.ZipFileExtensions]::ExtractToFile($entry, (Join-Path $folder 'esptool.exe'))
} finally {
    $archive.Dispose()
}
