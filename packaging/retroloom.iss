[Setup]
AppId=org.divemost.Retroloom
AppName=Retroloom
AppVersion=0.1.0-alpha.1
VersionInfoVersion=0.1.0.1
AppPublisher=divemost
DefaultDirName={localappdata}\Programs\Retroloom
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile=retroloom.ico
UninstallDisplayIcon={app}\retroloom.exe
OutputBaseFilename=Retroloom-0.1.0-alpha.1-Setup
OutputDir=..\target\installer
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Files]
Source: "..\target\release\retroloom.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"

[Icons]
Name: "{userprograms}\Retroloom"; Filename: "{app}\retroloom.exe"
