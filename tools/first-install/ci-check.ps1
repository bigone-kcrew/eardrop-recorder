$ErrorActionPreference = 'Stop'
$script = Join-Path $PSScriptRoot 'install.ps1'
$tokens = $null; $errors = $null
[System.Management.Automation.Language.Parser]::ParseFile($script, [ref]$tokens, [ref]$errors) | Out-Null
if ($errors.Count -ne 0) { $errors | ForEach-Object { Write-Error $_ }; exit 1 }
$url = 'https://github.com/espressif/esptool/releases/download/v4.9.1/esptool-v4.9.1-windows-amd64.zip'
$zip = Join-Path $env:RUNNER_TEMP 'esptool-4.9.1.zip'
Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $zip -MaximumRedirection 5
if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne '6d3d08187e21af57c6f2ba4ebbed9f1b53240d271a506ab888ddd0f5bfa8eaf7') { throw 'Downloaded archive hash mismatch' }
Add-Type -AssemblyName System.IO.Compression.FileSystem
$archive = [System.IO.Compression.ZipFile]::OpenRead($zip)
try {
    $exe = Join-Path $env:RUNNER_TEMP 'esptool.exe'
    [System.IO.Compression.ZipFileExtensions]::ExtractToFile($archive.GetEntry('esptool-windows-amd64/esptool.exe'), $exe)
} finally { $archive.Dispose() }
if ((Get-FileHash $exe -Algorithm SHA256).Hash -ne 'f8edeb5e81b9d36c0e181ca4d716644ff28495655fe66c97f08231bf3d00e73b') { throw 'Executable hash mismatch' }
& $exe --help | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'esptool --help failed' }
# Missing files must abort before detecting ports, downloading tools, or flashing.
$testDir = Join-Path $env:RUNNER_TEMP 'eardrop-installer-test'
New-Item -ItemType Directory -Force $testDir | Out-Null
Copy-Item $script (Join-Path $testDir 'install.ps1')
'' | & powershell.exe -NoLogo -NoProfile -File (Join-Path $testDir 'install.ps1')
if ($LASTEXITCODE -ne 1) { throw 'Missing image did not stop installer' }
Write-Host 'Installer syntax, official binary, and missing-file safety checks passed.'

exit 0
