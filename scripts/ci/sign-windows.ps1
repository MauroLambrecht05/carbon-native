# Windows code signing script — reads sign command from carbon.toml and executes it
# Usage: .\sign-windows.ps1 -File <path>

param(
  [Parameter(Mandatory = $true)]
  [string]$File
)

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$projectRoot = Split-Path -Parent (Split-Path -Parent $scriptDir)
$carbonToml = Join-Path $projectRoot "carbon.toml"

if (-not (Test-Path $File)) {
  Write-Error "File not found: $File"
  exit 1
}

if (-not (Test-Path $carbonToml)) {
  Write-Error "carbon.toml not found at $carbonToml"
  exit 1
}

# Parse carbon.toml for [signer.windows] section
$tomlContent = Get-Content $carbonToml -Raw
$signCommand = ""

if ($tomlContent -match '\[signer\.windows\]([\s\S]*?)(?=\[|$)') {
  $signerSection = $matches[1]
  if ($signerSection -match 'sign_command\s*=\s*"([^"]*)"') {
    $signCommand = $matches[1]
  }
}

if ([string]::IsNullOrWhiteSpace($signCommand)) {
  Write-Error "No [signer.windows] sign_command found in carbon.toml"
  exit 1
}

# Substitute $FILE with the actual file path
$signCommand = $signCommand -replace '\$FILE', $File

Write-Host "[sign-windows] Signing: $File"
Write-Host "[sign-windows] Command: $signCommand"

# Execute the sign command
Invoke-Expression $signCommand

if ($LASTEXITCODE -ne 0) {
  Write-Error "Signing failed with exit code $LASTEXITCODE"
  exit $LASTEXITCODE
}

Write-Host "[sign-windows] Signed successfully"
