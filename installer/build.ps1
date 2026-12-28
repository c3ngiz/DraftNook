# Builds the program and its installer: powershell -ExecutionPolicy Bypass -File installer\build.ps1
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false

$root = Split-Path -Parent $PSScriptRoot

function Invoke-Native {
    param(
        [Parameter(Mandatory = $true)]
        [scriptblock]$Command,
        [Parameter(Mandatory = $true)]
        [string]$FailureMessage
    )
    $previousErrorAction = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $global:LASTEXITCODE = 0
        & $Command
        $exitCode = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previousErrorAction
    }
    if ($exitCode -ne 0) {
        throw "$FailureMessage (exit code $exitCode)"
    }
}

function Find-InnoSetupCompiler {
    $fromPath = Get-Command ISCC.exe -ErrorAction SilentlyContinue
    if ($fromPath) {
        return $fromPath.Source
    }
    $roots = @(
        ${env:ProgramFiles(x86)},
        $env:ProgramFiles,
        $(if ($env:LOCALAPPDATA) { Join-Path $env:LOCALAPPDATA 'Programs' })
    ) | Where-Object { $_ }
    $roots |
        ForEach-Object { Join-Path $_ 'Inno Setup 6\ISCC.exe' } |
        Where-Object { Test-Path $_ } |
        Select-Object -First 1
}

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

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw 'Cargo is missing. Install Rust from https://rustup.rs'
}

$compiler = Find-InnoSetupCompiler
if (-not $compiler) {
    throw 'Inno Setup 6 is missing. Install it with: winget install JRSoftware.InnoSetup'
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

    Invoke-Native -FailureMessage 'The program could not be built.' -Command {
        cargo build --release --locked --bin draftnook
    }

    Invoke-Native -FailureMessage 'The installer could not be built.' -Command {
        & $compiler /Qp installer\draftnook.iss
    }

    Get-Item target\installer\*.exe
} finally {
    foreach ($entry in $envBackups.GetEnumerator()) {
        [Environment]::SetEnvironmentVariable($entry.Key, $entry.Value, 'Process')
    }
    Pop-Location
}
