[Setup]
AppId=org.divemost.Retroloom
AppName=Retroloom
AppVersion=0.2.0
; Windows needs four numbers. The fourth is the pre-release: alpha n is n,
; beta n is 100 + n, rc n is 200 + n, and a final release is 1000.
; main.rs's tests check both against Cargo.toml.
VersionInfoVersion=0.2.0.1000
AppPublisher=divemost
DefaultDirName={localappdata}\Programs\Retroloom
PrivilegesRequired=lowest
; The PATH task below changes HKCU\Environment only; Windows refreshes
; explorer's environment after setup when this flag is set.
ChangesEnvironment=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile=retroloom.ico
UninstallDisplayIcon={app}\retroloom.exe
OutputBaseFilename=Retroloom-0.2.0-Setup
OutputDir=..\target\installer
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
; Drawn from the icon by wizard_images.py; Setup picks the size that fits the DPI.
WizardImageFile=wizard\large-*.png
WizardSmallImageFile=wizard\small-*.png

[Files]
Source: "..\target\release\retroloom.exe"; DestDir: "{app}"; Flags: ignoreversion
; The console shim, named .com so PATHEXT resolves `retroloom` to it before the .exe.
Source: "..\target\release\retroloom-shim.exe"; DestDir: "{app}"; DestName: "retroloom.com"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"
Source: "PLAYBACK-LICENSES.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "fonts\*.txt"; DestDir: "{app}\fonts"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Retroloom"; Filename: "{app}\retroloom.exe"

[Tasks]
; Owner decision D1: offered and ticked by default. Changes HKCU only,
; never needs admin, and is removed again on uninstall — but only when
; setup itself added the entry; a {app} entry the user put on Path by
; hand survives (ownership is recorded under Software\divemost\Retroloom).
; No checkedonce: that flag would untick it for everyone upgrading from 0.1.0.
; UsePreviousTasks (the default) keeps each user's choice on later upgrades.
Name: "addtopath"; Description: "Add Retroloom to PATH for the command line"

[Run]
; Run the new executable once, hidden, so Windows' first-run check happens during setup instead of delaying the first real launch.
Filename: "{app}\retroloom.exe"; Parameters: "--warm-up"; StatusMsg: "Preparing Retroloom..."; Flags: runhidden waituntilterminated
; Same warm-up through the new shim, so Windows checks it during setup too.
Filename: "{app}\retroloom.com"; Parameters: "--warm-up"; StatusMsg: "Preparing the command line..."; Flags: runhidden waituntilterminated
; A "Launch Retroloom" tick box on the last page, ticked by default.
Filename: "{app}\retroloom.exe"; Description: "Launch Retroloom"; Flags: nowait postinstall skipifsilent

[Code]
const
  PathKey = 'Environment';
  PathValue = 'Path';
  // Ownership record: set only when setup itself added {app} to the user's
  // Path. An entry that was already there before setup (added by hand) is
  // never ours to remove, so uninstall must leave it alone.
  OwnerKey = 'Software\divemost\Retroloom';
  OwnerValue = 'PathAdded';

// The install directory as a plain string, e.g. C:\Users\me\AppData\Local\Programs\Retroloom.
function AppDir(): String;
begin
  Result := ExpandConstant('{app}');
end;

// True when the semicolon-separated Path already contains Dir as an entry.
// Padding both sides with ';' makes the first, middle and last cases the same.
// Windows paths ignore case, so the comparison does too.
function PathContains(Path, Dir: String): Boolean;
begin
  Result := Pos(';' + Uppercase(Dir) + ';', ';' + Uppercase(Path) + ';') > 0;
end;

// True when setup recorded adding {app} to the user's Path on an earlier
// install. Upgrades keep the record; a hand-added entry never gets one.
function PathOwnershipRecorded(): Boolean;
begin
  Result := RegValueExists(HKEY_CURRENT_USER, OwnerKey, OwnerValue);
end;

procedure RecordPathOwnership;
begin
  RegWriteDWordValue(HKEY_CURRENT_USER, OwnerKey, OwnerValue, 1);
end;

procedure ClearPathOwnership;
begin
  RegDeleteValue(HKEY_CURRENT_USER, OwnerKey, OwnerValue);
  RegDeleteKeyIfEmpty(HKEY_CURRENT_USER, OwnerKey);
  // Leave Software\divemost itself for other divemost apps unless it is empty.
  RegDeleteKeyIfEmpty(HKEY_CURRENT_USER, 'Software\divemost');
end;

// Append {app} to the user's Path (HKCU only, never setx). REG_EXPAND_SZ is
// read unexpanded and written back as REG_EXPAND_SZ, so %...% entries survive.
procedure AddToPath;
var
  Dir, Path: String;
begin
  Dir := AppDir();
  if not RegQueryStringValue(HKEY_CURRENT_USER, PathKey, PathValue, Path) then
  begin
    // A Path value of an unexpected type (so RegQueryStringValue failed
    // although the value exists) must not be overwritten with only {app}.
    if RegValueExists(HKEY_CURRENT_USER, PathKey, PathValue) then
    begin
      Log('HKCU\Environment\Path exists but is not a readable string; leaving PATH unchanged.');
      Exit;
    end;
    Path := '';
  end;
  if PathContains(Path, Dir) then
    Exit; // ours on an upgrade (record kept), or the user's (never recorded)
  if Path = '' then
    Path := Dir
  else
  begin
    while (Length(Path) > 0) and (Path[Length(Path)] = ';') do
      Path := Copy(Path, 1, Length(Path) - 1); // don't double an existing trailing ';'
    Path := Path + ';' + Dir;
  end;
  RegWriteExpandStringValue(HKEY_CURRENT_USER, PathKey, PathValue, Path);
  RecordPathOwnership;
end;

// Remove exactly the {app} entry we added; every other entry stays, and
// empty entries inside the list survive — though an empty entry at the
// very start or end is lost to the trimming below (';{app};b' -> 'b').
// Entries for other install folders are left alone.
procedure RemoveFromPath;
var
  Dir, OldPath, NewPath, Rest, Entry: String;
  P: Integer;
begin
  Dir := AppDir();
  if not RegQueryStringValue(HKEY_CURRENT_USER, PathKey, PathValue, OldPath) then
    Exit;
  if not PathContains(OldPath, Dir) then
    Exit;
  NewPath := '';
  Rest := OldPath;
  while Rest <> '' do
  begin
    P := Pos(';', Rest);
    if P = 0 then
    begin
      Entry := Rest;
      Rest := '';
    end
    else
    begin
      Entry := Copy(Rest, 1, P - 1);
      Rest := Copy(Rest, P + 1, Length(Rest));
    end;
    if CompareText(Entry, Dir) <> 0 then
    begin
      if NewPath = '' then
        NewPath := Entry
      else
        NewPath := NewPath + ';' + Entry;
    end;
  end;
  // Dropping the first or last entry can leave a dangling ';' on one side.
  while (Length(NewPath) > 0) and (NewPath[1] = ';') do
    NewPath := Copy(NewPath, 2, Length(NewPath));
  while (Length(NewPath) > 0) and (NewPath[Length(NewPath)] = ';') do
    NewPath := Copy(NewPath, 1, Length(NewPath) - 1);
  if NewPath = '' then
    RegDeleteValue(HKEY_CURRENT_USER, PathKey, PathValue)
  else
    RegWriteExpandStringValue(HKEY_CURRENT_USER, PathKey, PathValue, NewPath);
end;

// Undo the {app} Path entry, but only when setup itself added it (the
// ownership record exists). A hand-added {app} entry is never removed.
// Runs with the addtopath task unticked on install, and on uninstall.
procedure RemoveOwnedFromPath;
begin
  if not PathOwnershipRecorded() then
    Exit;
  RemoveFromPath;
  ClearPathOwnership;
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
    if IsTaskSelected('addtopath') then
      AddToPath
    else
      // Unticked on an upgrade: drop the entry a previous install added.
      RemoveOwnedFromPath;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
    RemoveOwnedFromPath;
end;
