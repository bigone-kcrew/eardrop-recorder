$ErrorActionPreference = 'Stop'
$tempDir = $null
try {
    $base = Split-Path -Parent $MyInvocation.MyCommand.Path
    Set-Location -LiteralPath $base
    Write-Host '이어들어 녹음기 USB 최초 설치 (ESP32-S3-ePaper-1.54G 전용)' -ForegroundColor Cyan
    Write-Host '이 작업은 보드 내부 플래시의 펌웨어와 파티션 구성을 변경합니다.'
    Write-Host '기존 설정과 녹음을 보존하려면 SD카드를 빼고, PC에 백업하세요.'
    Write-Host 'PC의 다른 ESP 기기는 분리하고, 데이터 전송이 가능한 USB 케이블을 사용하세요.'
    foreach ($name in @('bootloader.bin', 'partitions.bin', 'boot_app0.bin', 'firmware.bin', 'hashes.json')) {
        if (-not (Test-Path -LiteralPath (Join-Path $base $name) -PathType Leaf)) { throw "필요한 파일이 없습니다: $name" }
    }
    $hashes = Get-Content -Raw -LiteralPath (Join-Path $base 'hashes.json') -Encoding UTF8 | ConvertFrom-Json
    foreach ($name in @("bootloader.bin", "partitions.bin", "boot_app0.bin", "firmware.bin")) {
        if (-not $hashes.$name -or $hashes.$name -notmatch "^[a-fA-F0-9]{64}$") { throw "해시 목록이 올바르지 않습니다: $name" }
        $actual = (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $base $name)).Hash
        if ($actual -ne $hashes.$name) { throw "파일 해시가 다릅니다: $name. 킷을 다시 받으세요." }
    }
    $ports = @([System.IO.Ports.SerialPort]::GetPortNames() | Sort-Object)
    if ($ports.Count -eq 0) { throw 'COM 포트를 찾지 못했습니다. 데이터 USB 케이블을 연결하고, 보드의 BOOT 버튼을 누른 상태로 연결한 뒤 다시 시도하세요.' }
    Write-Host "`n연결된 COM 포트:"
    for ($i = 0; $i -lt $ports.Count; $i++) { Write-Host ("{0}. {1}" -f ($i + 1), $ports[$i]) }
    $choice = 0
    $rawChoice = Read-Host '이어들어 기기의 번호를 입력하세요 (취소: Enter)'
    if (-not $rawChoice) { Write-Host '설치하지 않았습니다.'; exit 0 }
    if (-not [int]::TryParse($rawChoice, [ref]$choice) -or $choice -lt 1 -or $choice -gt $ports.Count) { throw '잘못된 포트 번호입니다.' }
    $port = $ports[$choice - 1]
    Write-Host "`n인터넷 연결이 필요합니다. Espressif 공식 GitHub에서 esptool 4.9.1 (약 43 MB)을 내려받아 검사한 뒤 실행합니다."
    if ((Read-Host '계속하려면 Y 를 입력하세요') -notin @('Y', 'y')) { Write-Host '설치하지 않았습니다.'; exit 0 }
    $tempDir = Join-Path ([System.IO.Path]::GetTempPath()) ('eardrop-esptool-' + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $tempDir | Out-Null
    $zipFile = Join-Path $tempDir 'esptool.zip'
    $url = 'https://github.com/espressif/esptool/releases/download/v4.9.1/esptool-v4.9.1-windows-amd64.zip'
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $zipFile -MaximumRedirection 5
    if ((Get-FileHash -Algorithm SHA256 -LiteralPath $zipFile).Hash -ne '6d3d08187e21af57c6f2ba4ebbed9f1b53240d271a506ab888ddd0f5bfa8eaf7') { throw '공식 다운로드 파일의 해시가 다릅니다. 실행하지 않았습니다.' }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [System.IO.Compression.ZipFile]::OpenRead($zipFile)
    try {
        $entry = $archive.GetEntry('esptool-windows-amd64/esptool.exe')
        if ($null -eq $entry) { throw '다운로드한 파일에 esptool이 없습니다.' }
        $esptool = Join-Path $tempDir 'esptool.exe'
        [System.IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $esptool)
    } finally { $archive.Dispose() }
    if ((Get-FileHash -Algorithm SHA256 -LiteralPath $esptool).Hash -ne 'f8edeb5e81b9d36c0e181ca4d716644ff28495655fe66c97f08231bf3d00e73b') { throw '도구의 해시가 다릅니다. 실행하지 않았습니다.' }
    Write-Host "`n$port 에서 ESP32-S3 연결을 확인합니다."
    & $esptool --chip esp32s3 --port $port chip_id
    if ($LASTEXITCODE -ne 0) { throw 'ESP32-S3 연결에 실패했습니다. 포트와 USB 케이블을 확인하세요.' }
    Write-Host "`n선택한 포트: $port" -ForegroundColor Yellow
    Write-Host '이 포트의 보드에 이어들어 펌웨어를 설치합니다. 다른 기기라면 취소하세요.'
    if ((Read-Host '진행하려면 INSTALL 을 입력하세요') -cne 'INSTALL') { Write-Host '설치하지 않았습니다.'; exit 0 }
    & $esptool --chip esp32s3 --port $port --baud 460800 --before default_reset --after hard_reset write_flash -z --flash_mode keep --flash_freq keep --flash_size keep 0x0 .\bootloader.bin 0x8000 .\partitions.bin 0xe000 .\boot_app0.bin 0x10000 .\firmware.bin
    if ($LASTEXITCODE -ne 0) { throw '설치가 완료되지 않았습니다. 케이블과 포트를 확인하고 USB 설치를 다시 시도하세요.' }
    Write-Host "`n설치 명령이 완료됐습니다. SD카드를 넣고 기기를 켠 뒤 화면을 확인하세요." -ForegroundColor Green
    Write-Host '기기 시험 전에는 설치 성공과 녹음 동작이 확인된 것이 아닙니다.'
} catch {
    Write-Host "`n오류: $($_.Exception.Message)" -ForegroundColor Red
    Write-Host '오류 내용을 기록하세요. 연결 문제는 BOOT를 누른 채 USB에 연결한 후 다시 시도할 수 있습니다.'
    exit 1
} finally {
    if ($tempDir -and (Test-Path -LiteralPath $tempDir)) { Remove-Item -LiteralPath $tempDir -Recurse -Force -ErrorAction SilentlyContinue }
    Read-Host '창을 닫으려면 Enter를 누르세요' | Out-Null
}
