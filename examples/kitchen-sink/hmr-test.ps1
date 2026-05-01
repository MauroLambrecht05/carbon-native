# HMR round-trip timing test for kitchen-sink example
# Measures time from file modification to successful rebuild

param(
  [int]$timeout = 5000  # ms to wait for initial build
)

$ErrorActionPreference = "Stop"

$exampleDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$appFile = Join-Path $exampleDir "kitchen-sink.tsx"
$bundleFile = Join-Path (Join-Path $exampleDir "dist") "bundle.qbc.zst"

Write-Host "HMR Round-Trip Test" -ForegroundColor Cyan
Write-Host "==================="

# Ensure dist/bundle.qbc.zst exists
if (-not (Test-Path $bundleFile)) {
  Write-Host "Building initial bundle..." -ForegroundColor Yellow
  cd $exampleDir
  bun ..\..\cli\src\index.ts build | Out-Null
}

if (-not (Test-Path $bundleFile)) {
  Write-Host "FAIL: bundle.qbc.zst not found" -ForegroundColor Red
  exit 1
}

Write-Host "Starting carbon dev in background..." -ForegroundColor Yellow
$devProcess = Start-Process -FilePath "bun" -ArgumentList "..\..\cli\src\index.ts dev" `
  -WorkingDirectory $exampleDir `
  -NoNewWindow `
  -PassThru

# Give dev process time to start
Start-Sleep -Milliseconds 500

# Get initial bundle mtime
$initialMtime = (Get-Item $bundleFile).LastWriteTime
Write-Host "Initial bundle mtime: $initialMtime" -ForegroundColor Gray

Write-Host "Modifying $appFile..." -ForegroundColor Yellow
$content = Get-Content $appFile -Raw
$probe = "// hmr-probe-$(Get-Date -Format 'yyMMddHHmmss')"
$newContent = $content + "`n$probe`n"
Set-Content $appFile -Value $newContent -Encoding utf8 -NoNewline

# Start timer
$stopwatch = [System.Diagnostics.Stopwatch]::StartNew()
Write-Host "Waiting for rebuild..." -ForegroundColor Yellow

# Poll for bundle change (up to 3 seconds)
$maxWait = 3000
$pollInterval = 100
$elapsed = 0

while ($elapsed -lt $maxWait) {
  $currentMtime = (Get-Item $bundleFile).LastWriteTime
  if ($currentMtime -gt $initialMtime) {
    $stopwatch.Stop()
    Write-Host "Bundle rebuilt!" -ForegroundColor Green
    $roundTrip = $stopwatch.ElapsedMilliseconds
    Write-Host "HMR round-trip: $($roundTrip)ms" -ForegroundColor Green

    if ($roundTrip -lt 2000) {
      Write-Host "PASS (< 2000ms)" -ForegroundColor Green
      $exitCode = 0
    } else {
      Write-Host "SLOW (>= 2000ms)" -ForegroundColor Yellow
      $exitCode = 1
    }
    break
  }

  Start-Sleep -Milliseconds $pollInterval
  $elapsed += $pollInterval
}

if ($elapsed -ge $maxWait) {
  Write-Host "TIMEOUT: rebuild did not complete within 3s" -ForegroundColor Red
  $exitCode = 1
}

# Cleanup: revert file change
Write-Host "Reverting changes..." -ForegroundColor Gray
Set-Content $appFile -Value $content -Encoding utf8 -NoNewline

# Kill dev process
Write-Host "Stopping carbon dev..." -ForegroundColor Gray
Stop-Process -InputObject $devProcess -Force -ErrorAction SilentlyContinue
$devProcess.Dispose()

exit $exitCode
