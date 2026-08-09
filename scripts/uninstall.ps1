$ErrorActionPreference = "Stop"

$installDir = Join-Path $env:LOCALAPPDATA "Programs\Multus\bin"
$binaryPath = Join-Path $installDir "multus.exe"
$rule = "-" * 44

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

function Write-Skip {
    param([string]$Message)
    Write-Host "  $Message" -ForegroundColor DarkGray
}

function Normalize-PathEntry {
    param([string]$PathEntry)
    if ([string]::IsNullOrWhiteSpace($PathEntry)) { return "" }
    return $PathEntry.Trim().TrimEnd('\')
}

function Remove-PathEntry {
    param([string]$PathValue, [string]$Entry)

    $normalizedEntry = Normalize-PathEntry -PathEntry $Entry
    if ([string]::IsNullOrWhiteSpace($normalizedEntry) -or [string]::IsNullOrWhiteSpace($PathValue)) {
        return $PathValue
    }
    $parts = @()
    foreach ($candidate in ($PathValue -split ';')) {
        if ((Normalize-PathEntry -PathEntry $candidate) -ine $normalizedEntry) {
            if (-not [string]::IsNullOrWhiteSpace($candidate)) { $parts += $candidate }
        }
    }
    return ($parts -join ';')
}

Write-Host ""
Write-Host "MULTUS" -ForegroundColor DarkYellow -NoNewline
Write-Host "  Uninstall" -ForegroundColor DarkGray
Write-Host $rule -ForegroundColor DarkGray

Write-Step "Removing binary"
if (Test-Path $binaryPath -PathType Leaf) {
    Remove-Item -Path $binaryPath -Force
    Write-Ok "Removed $binaryPath"
}
else {
    Write-Skip "Not installed at $binaryPath"
}

if (Test-Path $installDir -PathType Container) {
    $remaining = Get-ChildItem -Path $installDir -Force -ErrorAction SilentlyContinue
    if ($null -eq $remaining -or $remaining.Count -eq 0) {
        Remove-Item -Path $installDir -Force
        Write-Ok "Removed empty $installDir"
    }
}

Write-Step "Restoring environment"
$userPath = [Environment]::GetEnvironmentVariable("Path", "User")
$newUserPath = Remove-PathEntry -PathValue $userPath -Entry $installDir
if ($newUserPath -ne $userPath) {
    [Environment]::SetEnvironmentVariable("Path", $newUserPath, "User")
    Write-Ok "Removed install directory from user PATH"
}

$newSessionPath = Remove-PathEntry -PathValue $env:Path -Entry $installDir
if ($newSessionPath -ne $env:Path) {
    $env:Path = $newSessionPath
    Write-Ok "Updated PATH for this session"
}

if ([Environment]::GetEnvironmentVariable("MULTUS_TUI_COMPACT", "User")) {
    [Environment]::SetEnvironmentVariable("MULTUS_TUI_COMPACT", $null, "User")
    Write-Ok "Cleared MULTUS_TUI_COMPACT"
}

Write-Host ""
Write-Host $rule -ForegroundColor DarkGray
Write-Host "  Done." -ForegroundColor Green
Write-Host ""
