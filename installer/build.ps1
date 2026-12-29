# Builds the program and its installer: powershell -ExecutionPolicy Bypass -File installer\build.ps1
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false

$root = Split-Path -Parent $PSScriptRoot

function Ensure-NasmInPath {
    if (Get-Command nasm -ErrorAction SilentlyContinue) {
        return
    }
    $roots = @(
        $env:ProgramFiles,
        ${env:ProgramFiles(x86)},
        $(if ($env:LOCALAPPDATA) { Join-Path $env:LOCALAPPDATA 'bin' })
    ) | Where-Object { $_ }
    $dir = $roots |
        ForEach-Object { Join-Path $_ 'NASM' } |
        Where-Object { Test-Path (Join-Path $_ 'nasm.exe') } |
        Select-Object -First 1
    if ($dir) {
        $env:PATH = "$dir;$env:PATH"
        return
    }
    if ($env:PROCESSOR_ARCHITECTURE -ne 'ARM64') {
        throw 'NASM is missing (required by avif-turbo on x64). Install it with: winget install NASM.NASM'
    }
}

$cargo = Get-Command cargo.exe -ErrorAction SilentlyContinue
if (-not $cargo) {
    throw 'Cargo is missing. Install Rust from https://rustup.rs'
}

$iexpress = Join-Path $env:SystemRoot 'System32\iexpress.exe'
if (-not (Test-Path -LiteralPath $iexpress)) {
    throw 'Windows IExpress is missing. Build the installer on Windows 10 or later.'
}

$envBackups = @{
    'PATH'      = [Environment]::GetEnvironmentVariable('PATH', 'Process')
    'RUSTFLAGS' = [Environment]::GetEnvironmentVariable('RUSTFLAGS', 'Process')
}

Push-Location $root
try {
    Ensure-NasmInPath

    $envFile = Join-Path $root '.env.google-drive'
    if (Test-Path $envFile) {
        Get-Content $envFile | ForEach-Object {
            $line = $_.Trim()
            if (-not $line -or $line.StartsWith('#')) { return }
            $parts = $line -split '=', 2
            if ($parts.Count -eq 2) {
                $name = $parts[0].Trim()
                $value = $parts[1].Trim().Trim('"').Trim("'")
                if ($name) {
                    if (-not $envBackups.ContainsKey($name)) {
                        $envBackups[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
                    }
                    [Environment]::SetEnvironmentVariable($name, $value, 'Process')
                }
            }
        }
    }

    # A new computer does not have the Visual C++ runtime, so it becomes a part of the program.
    $crtFlag = '-C target-feature=+crt-static'
    $previousRustflags = $envBackups['RUSTFLAGS']
    if ([string]::IsNullOrWhiteSpace($previousRustflags)) {
        $env:RUSTFLAGS = $crtFlag
    } elseif ($previousRustflags -notmatch 'target-feature=[^\s]*\+crt-static') {
        $env:RUSTFLAGS = "$previousRustflags $crtFlag"
    }

    # Windows PowerShell can treat Cargo's progress on stderr as a terminating error.
    $ErrorActionPreference = 'Continue'
    try {
        & $cargo.Source build --release --locked --bin draftnook
        if ($LASTEXITCODE -ne 0) { throw "Cargo build failed (exit code $LASTEXITCODE)." }
    } finally {
        $ErrorActionPreference = 'Stop'
    }

    $version = (Get-Item target\release\draftnook.exe).VersionInfo.ProductVersion
    if (-not $version) {
        throw 'Could not read the version of target\release\draftnook.exe.'
    }

    $output = New-Item -ItemType Directory -Force -Path target\installer
    $package = Join-Path $output.FullName 'DraftNook-setup.exe'
    $setup = Join-Path $output.FullName "DraftNook-$version-setup.exe"
    # IExpress resolves the paths in the SED file from its working directory.
    $arguments = '/N /Q installer\draftnook.sed'
    $process = Start-Process $iexpress -WorkingDirectory $root -ArgumentList $arguments -Wait -PassThru
    if ($process.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $package)) {
        throw "IExpress could not build the installer (exit code $($process.ExitCode)). Check the files in installer\draftnook.sed."
    }
    Move-Item -LiteralPath $package -Destination $setup -Force
    Get-Item -LiteralPath $setup
} finally {
    foreach ($entry in $envBackups.GetEnumerator()) {
        [Environment]::SetEnvironmentVariable($entry.Key, $entry.Value, 'Process')
    }
    Pop-Location
}
