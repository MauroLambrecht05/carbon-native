. "C:\Users\mauro\desktop\electrobun-bench\carbon-native\scripts\activate-msvc.ps1"
cd "C:\Users\mauro\desktop\electrobun-bench\carbon-native\packages\carbon-signer"
$output = & cargo build --release 2>&1
$output | Out-File -FilePath "C:\Users\mauro\desktop\electrobun-bench\carbon-native\packages\carbon-signer\build_output.txt" -Encoding UTF8
exit $LASTEXITCODE
