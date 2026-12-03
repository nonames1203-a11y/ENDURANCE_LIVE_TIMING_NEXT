[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$BaseUrl,
    [string]$TrackPath = "testdata/track.json",
    [string]$ConfigPath = "simulator/configs/endurance.synthetic.example.json",
    [string]$ScenarioPath = "artifacts/endurance-scenario.jsonl",
    [int]$SimulationSeconds = 10800,
    [string]$LoadDuration = "3h",
    [int]$Spectators = 200,
    [int]$StatsViewers = 0,
    [double]$DetailFraction = 0.1,
    [double]$SpeedFactor = 1.0,
    [string[]]$DriverKeys = @(),
    [switch]$AllowRemote
)

function ConvertTo-ProcessArgument([string]$Value) {
    if ($Value -match '[\s"]') {
        return '"' + $Value.Replace('"', '\"') + '"'
    }
    return $Value
}

$ErrorActionPreference = "Stop"
$originalIngestKey = $env:INGEST_KEY
$replayProcess = $null
$k6Process = $null

try {
    $uri = [Uri]$BaseUrl
    if ($uri.Scheme -notin @("http", "https")) {
        throw "BaseUrl harus menggunakan HTTP atau HTTPS."
    }
    $BaseUrl = $BaseUrl.TrimEnd("/")
    if ($Spectators -lt 1 -or $Spectators -gt 2000) {
        throw "Spectators harus antara 1 dan 2000."
    }
    if ($SimulationSeconds -lt 1 -or $SpeedFactor -le 0) {
        throw "SimulationSeconds dan SpeedFactor harus lebih besar dari nol."
    }
    if ($DetailFraction -lt 0 -or $DetailFraction -gt 1) {
        throw "DetailFraction harus antara 0 dan 1."
    }
    if ($StatsViewers -lt 0 -or $StatsViewers -gt 2000) {
        throw "StatsViewers harus antara 0 dan 2000."
    }

    $isLocal = $uri.Host -in @("localhost", "127.0.0.1", "::1")
    if (-not $isLocal -and -not $AllowRemote) {
        throw "Target remote ditolak. Gunakan -AllowRemote hanya untuk staging yang terisolasi."
    }
    if (-not $isLocal) {
        $confirmation = Read-Host "Ketik STAGING untuk mengonfirmasi bahwa target ini bukan produksi"
        if ($confirmation -cne "STAGING") {
            throw "Konfirmasi staging tidak cocok. Tidak ada proses yang dijalankan."
        }
    }

    if (-not $env:INGEST_KEY) {
        $secureKey = Read-Host "Masukkan INGEST_KEY untuk backend staging" -AsSecureString
        $bstr = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($secureKey)
        try {
            $env:INGEST_KEY = [Runtime.InteropServices.Marshal]::PtrToStringBSTR($bstr)
        }
        finally {
            [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($bstr)
        }
    }
    if (-not $env:INGEST_KEY) {
        throw "INGEST_KEY kosong. Replay dibatalkan."
    }

    Get-Command python -ErrorAction Stop | Out-Null
    Get-Command k6 -ErrorAction Stop | Out-Null
    python -m pip install -e "./simulator[dev]"
    if ($LASTEXITCODE -ne 0) { throw "Instalasi simulator Python gagal." }

    $resolvedTrack = (Resolve-Path -LiteralPath $TrackPath).Path
    $resolvedConfig = (Resolve-Path -LiteralPath $ConfigPath).Path
    $scenarioFullPath = [IO.Path]::GetFullPath($ScenarioPath)
    $artifactDir = Split-Path -Parent $scenarioFullPath
    if ([string]::IsNullOrWhiteSpace($artifactDir)) {
        $artifactDir = (Get-Location).Path
    }
    if (-not (Test-Path $artifactDir)) {
        New-Item -ItemType Directory -Path $artifactDir -Force | Out-Null
    }

    python -m endurance_sim.race --track $resolvedTrack --config $resolvedConfig --output $scenarioFullPath --duration-seconds $SimulationSeconds
    if ($LASTEXITCODE -ne 0) { throw "Pembuatan skenario race gagal." }

    $live = Invoke-RestMethod -Uri "$BaseUrl/api/public/live" -TimeoutSec 15
    if ($live.session.status -ne "running") {
        throw "Sesi backend belum running. Siapkan event, kelas, mobil, pembalap dan mulai sesi endurance terlebih dahulu."
    }
    if ($live.session.mode -ne "endurance") {
        throw "Sesi backend bukan mode endurance; simulator ini menguji driver swap dan progres mobil endurance."
    }

    $replayLog = Join-Path $artifactDir "race-replay.log"
    $replayError = Join-Path $artifactDir "race-replay-error.log"
    $k6Log = Join-Path $artifactDir "k6-spectators.log"
    $k6Error = Join-Path $artifactDir "k6-spectators-error.log"
    $k6Summary = Join-Path $artifactDir "k6-summary.json"

    $replayArgs = @("-m", "endurance_sim.replay", "--scenario", $scenarioFullPath, "--base-url", $BaseUrl, "--speed-factor", $SpeedFactor.ToString([Globalization.CultureInfo]::InvariantCulture))
    if ($AllowRemote) { $replayArgs += "--allow-remote" }

    $driverKeyCsv = $DriverKeys -join ","
    $k6Args = @(
        "run", "--summary-export", $k6Summary,
        "-e", "BASE_URL=$BaseUrl",
        "-e", "VUS=$Spectators",
        "-e", "DURATION=$LoadDuration",
        "-e", "DETAIL_FRACTION=$DetailFraction",
        "-e", "DRIVER_KEYS=$driverKeyCsv",
        "-e", "STATS_VUS=$StatsViewers",
        "loadtest/k6/spectators.js"
    )

    Write-Host "Memulai telemetry replay dan $Spectators spectator VUs."
    Write-Host "Skenario: $scenarioFullPath"
    Write-Host "Target: $BaseUrl"
    Write-Host "Log dan ringkasan: $artifactDir"

    $replayCommandLine = ($replayArgs | ForEach-Object { ConvertTo-ProcessArgument $_ }) -join " "
    $k6CommandLine = ($k6Args | ForEach-Object { ConvertTo-ProcessArgument $_ }) -join " "
    $replayProcess = Start-Process -FilePath "python" -ArgumentList $replayCommandLine -PassThru -RedirectStandardOutput $replayLog -RedirectStandardError $replayError
    $k6Process = Start-Process -FilePath "k6" -ArgumentList $k6CommandLine -PassThru -RedirectStandardOutput $k6Log -RedirectStandardError $k6Error

    while (-not $replayProcess.HasExited -and -not $k6Process.HasExited) {
        Start-Sleep -Seconds 2
    }
    if ($replayProcess.HasExited -and $replayProcess.ExitCode -ne 0) {
        if (-not $k6Process.HasExited) { Stop-Process -Id $k6Process.Id -Force }
        throw "Telemetry replay gagal. Periksa $replayError."
    }
    if ($k6Process.HasExited -and $k6Process.ExitCode -ne 0) {
        if (-not $replayProcess.HasExited) { Stop-Process -Id $replayProcess.Id -Force }
        throw "k6 gagal. Periksa $k6Error."
    }

    if (-not $replayProcess.HasExited) { Wait-Process -Id $replayProcess.Id }
    if (-not $k6Process.HasExited) { Wait-Process -Id $k6Process.Id }
    if ($replayProcess.ExitCode -ne 0 -or $k6Process.ExitCode -ne 0) {
        throw "Salah satu proses pengujian berakhir dengan error."
    }

    Write-Host "Pengujian selesai. Periksa k6-summary.json dan race-replay.log."
}
finally {
    if ($null -ne $originalIngestKey) {
        $env:INGEST_KEY = $originalIngestKey
    }
    else {
        Remove-Item Env:INGEST_KEY -ErrorAction SilentlyContinue
    }
}
