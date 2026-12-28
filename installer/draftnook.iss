; The installer of DraftNook. "installer\build.ps1" builds it with Inno Setup 6.
; It is for the current user, so it needs no administrator.

#define Program "..\target\release\draftnook.exe"
#ifndef Version
  #define Version GetStringFileInfo(AddBackslash(SourcePath) + Program, "ProductVersion")
#endif
#if Version == ""
  #error "Could not read ProductVersion from target\release\draftnook.exe"
#endif

[Setup]
; Windows recognizes an older version by this. It must never change.
AppId={{A2D49D0F-6A7B-4E0C-9A55-3B0F6E1C7D42}
AppName=DraftNook
AppVersion={#Version}
AppVerName=DraftNook {#Version}
DefaultDirName={autopf}\DraftNook
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
ChangesAssociations=yes
WizardStyle=modern
SetupIconFile=..\crates\draftnook-app\assets\icon.ico
UninstallDisplayIcon={app}\draftnook.exe
OutputDir=..\target\installer
OutputBaseFilename=DraftNook-{#Version}-setup

[Tasks]
Name: desktopicon; Description: "Create a &desktop shortcut"; Flags: unchecked

[Files]
Source: "{#Program}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE-MIT"; DestDir: "{app}"
Source: "..\LICENSE-APACHE"; DestDir: "{app}"
Source: "..\THIRD_PARTY.md"; DestDir: "{app}"

[Icons]
Name: "{autoprograms}\DraftNook"; Filename: "{app}\draftnook.exe"
Name: "{autodesktop}\DraftNook"; Filename: "{app}\draftnook.exe"; Tasks: desktopicon

[Registry]
; A double click on a design opens it. HKA is the part of the current user here.
Root: HKA; Subkey: "Software\Classes\.dnk"; ValueType: string; ValueData: "DraftNook.Design"; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKA; Subkey: "Software\Classes\DraftNook.Design"; ValueType: string; ValueData: "DraftNook design"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\DraftNook.Design\DefaultIcon"; ValueType: string; ValueData: "{app}\draftnook.exe,0"
Root: HKA; Subkey: "Software\Classes\DraftNook.Design\shell\open\command"; ValueType: string; ValueData: """{app}\draftnook.exe"" ""%1"""

[Run]
Filename: "{app}\draftnook.exe"; Description: "Start DraftNook"; Flags: nowait postinstall skipifsilent

; Uninstalling only removes what is listed above. Designs and settings stay.
