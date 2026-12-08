# sonarium desktop installer (windows)
#
#   irm https://raw.githubusercontent.com/sonariumapp/sonarium-desktop/main/install.ps1 | iex
#
# the desktop port is not released yet, so this exits with a clear message
# until a public release with an installer exists.

param(
  [string]$Version = "latest",
  [string]$Repo = "sonariumapp/sonarium-desktop"
)

$ErrorActionPreference = "Stop"
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

function Fail($Message) {
  Write-Host "sonarium: $Message" -ForegroundColor Red
  exit 1
}

if ($env:SONARIUM_REPO) { $Repo = $env:SONARIUM_REPO }

$releaseUrl = if ($Version -eq "latest") {
  "https://api.github.com/repos/$Repo/releases/latest"
} else {
  "https://api.github.com/repos/$Repo/releases/tags/v$($Version.TrimStart('v'))"
}

try {
  $release = Invoke-RestMethod -Uri $releaseUrl -Headers @{ "User-Agent" = "sonarium-installer" }
} catch {
  Fail "no public sonarium desktop release found. the port is not released yet."
}

$architecture = if ([Environment]::Is64BitOperatingSystem) { "x64" } else { "x86" }
$assets = $release.assets | Where-Object { $_.name -match "setup.*\.exe$|\.msi$" -and $_.name -match $architecture }
if (-not $assets) {
  $assets = $release.assets | Where-Object { $_.name -match "setup.*\.exe$|\.msi$" }
}
if (-not $assets) {
  Fail "release has no Windows installer asset."
}

$asset = $assets | Select-Object -First 1
$temp = Join-Path $env:TEMP ("sonarium-" + [Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $temp | Out-Null

try {
  $file = Join-Path $temp $asset.name
  Write-Host "downloading $($asset.name)"
  Invoke-WebRequest -Uri $asset.browser_download_url -OutFile $file -UseBasicParsing

  $checksum = $release.assets | Where-Object { $_.name -eq "$($asset.name).sha256" }
  if ($checksum) {
    $checksumFile = Join-Path $temp "$($asset.name).sha256"
    Invoke-WebRequest -Uri $checksum.browser_download_url -OutFile $checksumFile -UseBasicParsing
    $expected = (Get-Content $checksumFile -Raw).Split(" ")[0].Trim().ToLower()
    $actual = (Get-FileHash -Algorithm SHA256 -Path $file).Hash.ToLower()
    if ($expected -ne $actual) { Fail "sha256 mismatch" }
  }

  if ($asset.name -match "\.msi$") {
    $process = Start-Process msiexec.exe -ArgumentList "/i", "`"$file`"", "/qn", "/norestart" -Wait -PassThru
  } else {
    $process = Start-Process $file -ArgumentList "/S" -Wait -PassThru
  }

  if ($process.ExitCode -ne 0) {
    Fail "installer exited with $($process.ExitCode)"
  }

  Write-Host "installed sonarium desktop"
} finally {
  Remove-Item -Recurse -Force $temp -ErrorAction SilentlyContinue
}
