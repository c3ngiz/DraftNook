# IExpress runs this from its temporary folder. Windows Settings runs the installed
# copy with -Uninstall. Only the files below belong to the installer.
param([switch]$Uninstall, [switch]$Silent)

$ErrorActionPreference = 'Stop'
$folder = Join-Path $env:LOCALAPPDATA 'Programs\DraftNook'
$program = Join-Path $folder 'draftnook.exe'
$files = 'draftnook.exe', 'LICENSE-MIT', 'LICENSE-APACHE', 'THIRD_PARTY.md', 'setup.ps1'
$menu = Join-Path ([Environment]::GetFolderPath('Programs', 'DoNotVerify')) 'DraftNook.lnk'
$desktop = Join-Path ([Environment]::GetFolderPath('DesktopDirectory', 'DoNotVerify')) 'DraftNook.lnk'
$classes = 'Software\Classes'
$apps = 'Software\Microsoft\Windows\CurrentVersion\Uninstall'
$open = '"{0}" "%1"' -f $program

function Show-Setup {
    $form = New-Object Windows.Forms.Form -Property @{
        Text = 'DraftNook Setup'
        Icon = [Drawing.Icon]::ExtractAssociatedIcon("$PSScriptRoot\draftnook.exe")
        ClientSize = '380,190'
        Font = [Drawing.Font]::new('Segoe UI', 9)
        StartPosition = 'CenterScreen'
        FormBorderStyle = 'FixedDialog'
        MaximizeBox = $false
        MinimizeBox = $false
    }
    $icon = New-Object Windows.Forms.PictureBox -Property @{
        Image = $form.Icon.ToBitmap(); Location = '20,22'; SizeMode = 'AutoSize'
    }
    $title = New-Object Windows.Forms.Label -Property @{
        Text = "Install DraftNook $version"; Location = '62,14'; AutoSize = $true
        Font = [Drawing.Font]::new('Segoe UI Semibold', 12)
    }
    $scope = New-Object Windows.Forms.Label -Property @{
        Text = 'For this Windows account only'; Location = '64,40'; AutoSize = $true
    }
    $shortcut = New-Object Windows.Forms.CheckBox -Property @{
        Text = 'Create a desktop shortcut'; Location = '22,78'; AutoSize = $true
        Checked = Test-Path -LiteralPath $desktop
    }
    $start = New-Object Windows.Forms.CheckBox -Property @{
        Text = 'Start DraftNook after installation'; Location = '22,105'; AutoSize = $true
        Checked = $true
    }
    $install = New-Object Windows.Forms.Button -Property @{
        Text = 'Install'; Location = '182,144'; Size = '84,28'; DialogResult = 'OK'
    }
    $cancel = New-Object Windows.Forms.Button -Property @{
        Text = 'Cancel'; Location = '276,144'; Size = '84,28'; DialogResult = 'Cancel'
    }
    $form.Controls.AddRange(@($icon, $title, $scope, $shortcut, $start, $install, $cancel))
    $form.AcceptButton = $install
    $form.CancelButton = $cancel
    try {
        if ($form.ShowDialog() -eq 'OK') {
            return @{ Desktop = $shortcut.Checked; Start = $start.Checked }
        }
    } finally {
        $form.Dispose()
    }
}

function Set-Shortcut($path, $enabled) {
    $link = $shell.CreateShortcut($path)
    if ($link.TargetPath -and $link.TargetPath -ne $program) { return }
    if ($enabled) {
        [IO.Directory]::CreateDirectory((Split-Path -Parent $path)) | Out-Null
        $link.TargetPath = $program
        $link.WorkingDirectory = $folder
        $link.Save()
    } elseif ($link.TargetPath) {
        Remove-Item -LiteralPath $path
    }
}

function Install-DraftNook {
    if (-not [Environment]::Is64BitOperatingSystem -or [Environment]::OSVersion.Version.Major -lt 10) {
        throw 'DraftNook needs 64-bit Windows 10 or later.'
    }
    # Two uninstallers must never manage the same files.
    if (Test-Path "HKCU:\$apps\{A2D49D0F-6A7B-4E0C-9A55-3B0F6E1C7D42}_is1") {
        throw 'Uninstall the old version of DraftNook in Windows Settings first. Your designs and settings will stay.'
    }
    [IO.Directory]::CreateDirectory($folder) | Out-Null
    # Keep a launchable executable even if power is lost during an upgrade.
    # The updater also retains its own backup until the new editor starts.
    $staged = Join-Path $folder ([IO.Path]::GetRandomFileName())
    $previous = Join-Path $folder ([IO.Path]::GetRandomFileName())
    try {
        [IO.File]::Copy("$PSScriptRoot\draftnook.exe", $staged)
        foreach ($file in $files) {
            if ($file -ne 'draftnook.exe') {
                Copy-Item -LiteralPath "$PSScriptRoot\$file" -Destination $folder -Force
            }
        }
        if ([IO.File]::Exists($program)) {
            [IO.File]::Replace($staged, $program, $previous)
            [IO.File]::Delete($previous)
        } else {
            [IO.File]::Move($staged, $program)
        }
    } finally {
        [IO.File]::Delete($staged)
    }

    $command = '"{0}\powershell.exe" -NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File "{1}\setup.ps1" -Uninstall' -f $PSHOME, $folder
    $entry = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$apps\DraftNook")
    $entry.SetValue('DisplayName', 'DraftNook')
    $entry.SetValue('DisplayVersion', $version)
    $entry.SetValue('DisplayIcon', $program)
    $entry.SetValue('InstallLocation', $folder)
    $entry.SetValue('UninstallString', $command)
    $entry.SetValue('QuietUninstallString', "$command -Silent")
    $entry.SetValue('NoModify', 1)
    $entry.SetValue('NoRepair', 1)
    $entry.Close()

    Set-Shortcut $menu $true
    if (-not $Silent) { Set-Shortcut $desktop $options.Desktop }

    $key = "HKEY_CURRENT_USER\$classes\DraftNook.Design"
    [Microsoft.Win32.Registry]::SetValue($key, '', 'DraftNook design')
    [Microsoft.Win32.Registry]::SetValue("$key\DefaultIcon", '', "$program,0")
    [Microsoft.Win32.Registry]::SetValue("$key\shell\open\command", '', $open)
    $extension = "HKEY_CURRENT_USER\$classes\.dnk"
    if (-not [Microsoft.Win32.Registry]::GetValue($extension, '', $null)) {
        [Microsoft.Win32.Registry]::SetValue($extension, '', 'DraftNook.Design')
    }
}

function Uninstall-DraftNook {
    foreach ($file in $files) {
        $path = Join-Path $folder $file
        if (Test-Path -LiteralPath $path -PathType Leaf) { Remove-Item -LiteralPath $path }
    }
    if ((Test-Path -LiteralPath $folder) -and -not (Get-ChildItem -LiteralPath $folder -Force)) {
        Remove-Item -LiteralPath $folder
    }
    Set-Shortcut $menu $false
    Set-Shortcut $desktop $false

    $user = [Microsoft.Win32.Registry]::CurrentUser
    $extension = $user.OpenSubKey("$classes\.dnk", $true)
    if ($extension) {
        if ($extension.GetValue('') -eq 'DraftNook.Design') { $extension.DeleteValue('') }
        if (!$extension.ValueCount -and !$extension.SubKeyCount) { $user.DeleteSubKey("$classes\.dnk") }
        $extension.Close()
    }
    $command = "HKEY_CURRENT_USER\$classes\DraftNook.Design\shell\open\command"
    if ([Microsoft.Win32.Registry]::GetValue($command, '', $null) -eq $open) {
        $user.DeleteSubKeyTree("$classes\DraftNook.Design", $false)
    }
    $user.DeleteSubKeyTree("$apps\DraftNook", $false)
}

try {
    Add-Type -AssemblyName System.Windows.Forms
    [Windows.Forms.Application]::EnableVisualStyles()
    $shell = New-Object -ComObject WScript.Shell
    $options = $null
    if ($Uninstall) {
        $prompt = 'Uninstall DraftNook? Your designs and settings will stay.'
        if (-not $Silent -and [Windows.Forms.MessageBox]::Show($prompt, 'DraftNook', 'YesNo') -ne 'Yes') { return }
        Uninstall-DraftNook
    } else {
        $version = (Get-Item -LiteralPath "$PSScriptRoot\draftnook.exe").VersionInfo.ProductVersion
        if (-not $Silent) {
            $options = Show-Setup
            if (-not $options) { return }
        }
        Install-DraftNook
    }
    # Tell Explorer that the file association changed.
    Add-Type -Namespace DraftNook -Name Shell -MemberDefinition '
        [System.Runtime.InteropServices.DllImport("shell32.dll")]
        public static extern void SHChangeNotify(int id, int flags, IntPtr first, IntPtr second);'
    [DraftNook.Shell]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
    if ($options.Start) { Start-Process -FilePath $program -WorkingDirectory $folder }
} catch {
    if ($Silent) { throw }
    $message = $_.Exception.Message
    if ($_.Exception -is [IO.IOException]) { $message += ' Close DraftNook and try again.' }
    [Windows.Forms.MessageBox]::Show($message, 'DraftNook Setup', 'OK', 'Error') | Out-Null
    exit 1
}
