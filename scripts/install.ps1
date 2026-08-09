param(
    [switch]$DryRun,
    [ValidateSet("auto", "interactive", "compact")]
    [string]$UiMode = "auto"
)

$ErrorActionPreference = "Stop"

$repoOwner = "raytrifeno"
$repoName = "Multus-CLI"
$binaryName = "multus.exe"
$assetName = "multus-windows-x64.zip"
$downloadUrl = "https://github.com/$repoOwner/$repoName/releases/latest/download/$assetName"
$installDir = Join-Path $env:LOCALAPPDATA "Programs\Multus\bin"
$installPath = Join-Path $installDir $binaryName
$rule = "-" * 44

function Write-Banner {
    Write-Host ""
    Write-Host "MULTUS" -ForegroundColor DarkYellow -NoNewline
    Write-Host "  Document toolkit" -ForegroundColor DarkGray
    Write-Host $rule -ForegroundColor DarkGray
}

function Write-Field {
    param([string]$Label, [string]$Value)
    Write-Host ("  {0,-14} {1}" -f $Label, $Value)
}

function Write-Step {
    param([string]$Message)
    Write-Host ""
    Write-Host "> " -ForegroundColor DarkYellow -NoNewline
    Write-Host $Message
}

function Write-Ok {
    param([string]$Message)
    Write-Host "  OK " -ForegroundColor Green -NoNewline
    Write-Host $Message
}

function Normalize-PathEntry {
    param([string]$PathEntry)
    if ([string]::IsNullOrWhiteSpace($PathEntry)) { return "" }
    return $PathEntry.Trim().TrimEnd('\')
}

function Path-ContainsEntry {
    param([string]$PathValue, [string]$Entry)

    $normalizedEntry = Normalize-PathEntry -PathEntry $Entry
    if ([string]::IsNullOrWhiteSpace($normalizedEntry) -or [string]::IsNullOrWhiteSpace($PathValue)) {
        return $false
    }
    foreach ($candidate in ($PathValue -split ';')) {
        if ((Normalize-PathEntry -PathEntry $candidate) -ieq $normalizedEntry) { return $true }
    }
    return $false
}

function Ensure-InstallPathInUserPath {
    param([string]$PathToAdd)

    $updatedUserPath = $false
    $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
    if (-not (Path-ContainsEntry -PathValue $userPath -Entry $PathToAdd)) {
        $newUserPath = if ([string]::IsNullOrWhiteSpace($userPath)) { $PathToAdd } else { "$userPath;$PathToAdd" }
        [Environment]::SetEnvironmentVariable("Path", $newUserPath, "User")
        $updatedUserPath = $true
    }

    $updatedSessionPath = $false
    if (-not (Path-ContainsEntry -PathValue $env:Path -Entry $PathToAdd)) {
        $env:Path = if ([string]::IsNullOrWhiteSpace($env:Path)) { $PathToAdd } else { "$env:Path;$PathToAdd" }
        $updatedSessionPath = $true
    }

    return @{ UpdatedUserPath = $updatedUserPath; UpdatedSessionPath = $updatedSessionPath }
}

function Apply-UiMode {
    param([string]$Mode)
    if ($Mode -ne "compact") { return }
    [Environment]::SetEnvironmentVariable("MULTUS_TUI_COMPACT", "1", "User")
    $env:MULTUS_TUI_COMPACT = "1"
    Write-Ok "Compact layout enabled"
}

Write-Banner
Write-Field "Platform" ("Windows ({0})" -f $env:PROCESSOR_ARCHITECTURE)
Write-Field "Release" $assetName
Write-Field "Install to" $installDir
Write-Field "UI mode" $UiMode

if ($DryRun) {
    Write-Step "Dry run"
    Write-Ok "Nothing was downloaded or changed."
    Write-Host ""
    exit 0
}

$tempRoot = Join-Path $env:TEMP ("multus-install-" + [Guid]::NewGuid().ToString("N"))
$archivePath = Join-Path $tempRoot $assetName
$extractDir = Join-Path $tempRoot "extract"

try {
    New-Item -ItemType Directory -Path $tempRoot -Force | Out-Null
    New-Item -ItemType Directory -Path $extractDir -Force | Out-Null
    New-Item -ItemType Directory -Path $installDir -Force | Out-Null

    Write-Step "Downloading"
    $progress = $ProgressPreference
    try {
        # The built-in progress bar is far slower than the download itself.
        $ProgressPreference = "SilentlyContinue"
        Invoke-WebRequest -Uri $downloadUrl -OutFile $archivePath -UseBasicParsing
    }
    finally {
        $ProgressPreference = $progress
    }
    Write-Ok ("Fetched {0:N1} MB" -f ((Get-Item $archivePath).Length / 1MB))

    Write-Step "Installing"
    Expand-Archive -Path $archivePath -DestinationPath $extractDir -Force
    $extractedBinary = Join-Path $extractDir $binaryName
    if (-not (Test-Path $extractedBinary -PathType Leaf)) {
        throw "Archive did not contain $binaryName."
    }

    Copy-Item -Path $extractedBinary -Destination $installPath -Force
    Write-Ok "Installed $installPath"

    $pathState = Ensure-InstallPathInUserPath -PathToAdd $installDir
    if ($pathState.UpdatedUserPath) { Write-Ok "Added install directory to user PATH" }
    Apply-UiMode -Mode $UiMode

    # Windows PowerShell 5.1 cannot assign from a try/catch expression.
    $version = "unknown"
    try {
        $version = (& $installPath --version 2>$null | Select-Object -First 1)
    }
    catch {
        $version = "unknown"
    }

    Write-Host ""
    Write-Host $rule -ForegroundColor DarkGray
    Write-Host "  Ready " -ForegroundColor Green -NoNewline
    Write-Host " $version"
    if ($pathState.UpdatedSessionPath -or (Get-Command multus -ErrorAction SilentlyContinue)) {
        Write-Host "  Run " -NoNewline
        Write-Host "multus" -ForegroundColor DarkYellow -NoNewline
        Write-Host " to start."
    }
    else {
        Write-Host "  Open a new terminal, then run " -NoNewline
        Write-Host "multus" -ForegroundColor DarkYellow -NoNewline
        Write-Host "."
    }
    Write-Host ""
}
catch {
    Write-Host ""
    Write-Host ("  X {0}" -f $_.Exception.Message) -ForegroundColor Red
    Write-Host ""
    exit 1
}
finally {
    if (Test-Path $tempRoot -PathType Container) {
        Remove-Item -Path $tempRoot -Recurse -Force -ErrorAction SilentlyContinue
    }
}
