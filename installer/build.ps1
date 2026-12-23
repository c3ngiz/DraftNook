# Builds the program and its installer: powershell -ExecutionPolicy Bypass -File installer\build.ps1
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)

$places = "${env:ProgramFiles(x86)}\Inno Setup 6", "$env:LOCALAPPDATA\Programs\Inno Setup 6"
$compiler = $places | ForEach-Object { "$_\ISCC.exe" } | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $compiler) {
    throw 'Inno Setup 6 is missing. Install it with: winget install JRSoftware.InnoSetup'
}

# A new computer does not have the Visual C++ runtime, so it becomes a part of the program.
$env:RUSTFLAGS = '-C target-feature=+crt-static'
try { cargo build --release --locked } finally { Remove-Item Env:RUSTFLAGS }
if ($LASTEXITCODE -ne 0) { throw 'The program could not be built.' }

& $compiler /Qp installer\draftnook.iss
if ($LASTEXITCODE -ne 0) { throw 'The installer could not be built.' }
Get-Item target\installer\*.exe
