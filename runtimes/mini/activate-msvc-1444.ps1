# Activates MSVC 14.44 + Zig + Rust 1.95 in the current PowerShell session.
$ErrorActionPreference = "SilentlyContinue"
$vcvars = "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat"
if (-not (Test-Path $vcvars)) { throw "vcvars64.bat not found at $vcvars" }
$envDump = [System.IO.Path]::GetTempFileName()
$cmdLine = "`"$vcvars`" -vcvars_ver=14.44 >NUL 2>&1 && set > `"$envDump`""
& cmd /c $cmdLine 2>$null | Out-Null
$wantedKeys = @('PATH','INCLUDE','LIB','LIBPATH','VCINSTALLDIR','VCToolsInstallDir','WindowsSdkDir','WindowsSDKVersion','UCRTVersion','UniversalCRTSdkDir','VSCMD_ARG_HOST_ARCH','VSCMD_ARG_TGT_ARCH','VCIDEInstallDir','DevEnvDir','VS170COMNTOOLS','WindowsLibPath','ExtensionSdkDir','VSINSTALLDIR','Framework40Version','FrameworkDir','FrameworkVersion','UCRTContentRoot','VCToolsRedistDir','VCToolsVersion','WindowsSdkBinPath','WindowsSdkVerBinPath','__VSCMD_PREINIT_PATH')
Get-Content $envDump | ForEach-Object {
    $kv = $_ -split '=', 2
    if ($kv.Count -eq 2 -and $wantedKeys -contains $kv[0]) {
        Set-Item "env:$($kv[0])" $kv[1]
    }
}
Remove-Item $envDump -Force -ErrorAction SilentlyContinue
$zigDir = "C:\Users\mauro\AppData\Local\zig\current"
if ((Test-Path "$zigDir\zig.exe") -and ($env:PATH -notlike "*$zigDir*")) {
    $env:PATH = "$zigDir;" + $env:PATH
}
$cargoBin = "$env:USERPROFILE\.cargo\bin"
if ((Test-Path "$cargoBin\cargo.exe") -and ($env:PATH -notlike "*$cargoBin*")) {
    $env:PATH = "$cargoBin;" + $env:PATH
}
Write-Host "[activate-msvc-1444] VCToolsVersion: $env:VCToolsVersion"
