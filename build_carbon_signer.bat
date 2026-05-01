@echo off
call scripts\activate-msvc.ps1 > nul 2>&1
cd packages\carbon-signer
cargo check 2>&1 > build_check.txt
exit /b
