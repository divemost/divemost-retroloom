[Setup]
AppId=org.divemost.Retroloom
AppName=Retroloom
AppVersion=0.1.0-alpha.4
VersionInfoVersion=0.1.0.4
AppPublisher=divemost
DefaultDirName={localappdata}\Programs\Retroloom
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile=retroloom.ico
UninstallDisplayIcon={app}\retroloom.exe
OutputBaseFilename=Retroloom-0.1.0-alpha.4-Setup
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
; A "Launch Retroloom" tick box on the last page, ticked by default.
Filename: "{app}\retroloom.exe"; Description: "Launch Retroloom"; Flags: nowait postinstall skipifsilent
