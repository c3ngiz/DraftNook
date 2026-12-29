[Version]
Class=IEXPRESS
SEDVersion=3

[Options]
PackagePurpose=InstallApp
ShowInstallProgramWindow=1
HideExtractAnimation=1
UseLongFileName=1
InsideCompressed=0
CAB_FixedSize=0
CAB_ResvCodeSigning=0
RebootMode=N
InstallPrompt=
DisplayLicense=
FinishMessage=
TargetName=target\installer\DraftNook-setup.exe
FriendlyName=DraftNook Setup
AppLaunched=powershell.exe -NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy Bypass -File .\setup.ps1
PostInstallCmd=<None>
AdminQuietInstCmd=powershell.exe -NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy Bypass -File .\setup.ps1 -Silent
UserQuietInstCmd=powershell.exe -NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy Bypass -File .\setup.ps1 -Silent
SourceFiles=SourceFiles

[Strings]
FILE0="setup.ps1"
FILE1="draftnook.exe"
FILE2="LICENSE-MIT"
FILE3="LICENSE-APACHE"
FILE4="THIRD_PARTY.md"

[SourceFiles]
SourceFiles0=.\installer\
SourceFiles1=.\target\release\
SourceFiles2=.\

[SourceFiles0]
%FILE0%=
[SourceFiles1]
%FILE1%=
[SourceFiles2]
%FILE2%=
%FILE3%=
%FILE4%=
