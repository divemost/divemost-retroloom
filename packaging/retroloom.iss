[Setup]
AppId=org.divemost.Retroloom
AppName=Retroloom
AppVersion=0.1.0-beta.2
; Windows needs four numbers. The fourth is the pre-release: alpha n is n,
; beta n is 100 + n, rc n is 200 + n, and a final release is 1000.
; main.rs's tests check both against Cargo.toml.
VersionInfoVersion=0.1.0.102
AppPublisher=divemost
DefaultDirName={localappdata}\Programs\Retroloom
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile=retroloom.ico
UninstallDisplayIcon={app}\retroloom.exe
OutputBaseFilename=Retroloom-0.1.0-beta.2-Setup
OutputDir=..\target\installer
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
; Drawn from the icon by wizard_images.py; Setup picks the size that fits the DPI.
WizardImageFile=wizard\large-*.png
WizardSmallImageFile=wizard\small-*.png

[Files]
Source: "..\target\release\retroloom.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"
Source: "PLAYBACK-LICENSES.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "fonts\*.txt"; DestDir: "{app}\fonts"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Retroloom"; Filename: "{app}\retroloom.exe"

[Run]
; Run the new executable once, hidden, so Windows' first-run check happens during setup instead of delaying the first real launch.
Filename: "{app}\retroloom.exe"; Parameters: "--warm-up"; StatusMsg: "Preparing Retroloom..."; Flags: runhidden waituntilterminated
; A "Launch Retroloom" tick box on the last page, ticked by default.
Filename: "{app}\retroloom.exe"; Description: "Launch Retroloom"; Flags: nowait postinstall skipifsilent
