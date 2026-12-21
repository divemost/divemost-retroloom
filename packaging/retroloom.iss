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
  // Path. It stores the exact directory string that was appended, so a
  // later install to a different folder can never make uninstall remove an
  // unrelated entry — the recorded entry is removed, whatever {app} is.
  // An entry that was already there before setup (added by hand) is never
  // ours to remove, so uninstall must leave it alone.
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

// True when setup recorded adding a directory to the user's Path on an
// earlier install. Upgrades keep the record; a hand-added entry never gets
// one. Returns the recorded directory in OwnedDir.
function PathOwnershipRecorded(var OwnedDir: String): Boolean;
begin
  OwnedDir := '';
  if not RegValueExists(HKEY_CURRENT_USER, OwnerKey, OwnerValue) then
  begin
    Result := False;
    Exit;
  end;
  if RegQueryStringValue(HKEY_CURRENT_USER, OwnerKey, OwnerValue, OwnedDir) and (OwnedDir <> '') then
    Result := True
  else
  begin
    // Migration: unreleased 0.2.0 development builds wrote a DWORD 1 that
    // only said "we added an entry" without naming it. No released version
    // has ever written it, so treat it as owning the current {app}: the
    // safest reading of what that old record meant.
    OwnedDir := AppDir();
    Result := True;
  end;
end;

// Record that setup added Dir to the user's Path, storing the exact
// directory so uninstall removes that entry even if {app} changes later.
procedure RecordPathOwnership(Dir: String);
var
  Saved: String;
begin
  // Read the record back: an unsaved record would leave the new Path entry
  // with no owner, so uninstall would never remove it.
  if not (RegWriteStringValue(HKEY_CURRENT_USER, OwnerKey, OwnerValue, Dir) and
          RegQueryStringValue(HKEY_CURRENT_USER, OwnerKey, OwnerValue, Saved) and
          (CompareText(Saved, Dir) = 0)) then
    Log('Saving the PATH ownership record failed; uninstall will leave the entry.');
end;

procedure ClearPathOwnership;
begin
  RegDeleteValue(HKEY_CURRENT_USER, OwnerKey, OwnerValue);
  RegDeleteKeyIfEmpty(HKEY_CURRENT_USER, OwnerKey);
  // Leave Software\divemost itself for other divemost apps unless it is empty.
  RegDeleteKeyIfEmpty(HKEY_CURRENT_USER, 'Software\divemost');
end;

procedure RemoveOwnedFromPath; forward;

// Append {app} to the user's Path (HKCU only, never setx). REG_EXPAND_SZ is
// read unexpanded and written back as REG_EXPAND_SZ, so %...% entries survive.
procedure AddToPath;
var
  Dir, Path, Check, Owned: String;
begin
  Dir := AppDir();
  // Installed into a different folder than the one setup added before:
  // take the old entry off first, or it would be left with no record.
  if PathOwnershipRecorded(Owned) and (CompareText(Owned, Dir) <> 0) then
  begin
    RemoveOwnedFromPath;
    // Still recorded means the old entry couldn't be removed. Don't add the
    // new one: its record would replace the old one and orphan that entry.
    if PathOwnershipRecorded(Owned) then
    begin
      Log('The PATH entry for the previous install folder could not be removed; not adding the new one.');
      Exit;
    end;
  end;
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
  // Inno's registry writes report no success or failure, so read the value
  // back before recording ownership; a record for an entry that never
  // landed on Path would make uninstall remove a healthy entry later.
  if RegQueryStringValue(HKEY_CURRENT_USER, PathKey, PathValue, Check) and PathContains(Check, Dir) then
    RecordPathOwnership(Dir)
  else
    Log('Writing HKCU\Environment\Path failed or did not take effect; not recording ownership.');
end;

// Remove exactly the owned entry Dir we added; every other entry stays, and
// empty entries inside the list survive — though an empty entry at the
// very start or end is lost to the trimming below (';{app};b' -> 'b').
// Entries for other install folders are left alone.
procedure RemoveFromPath(Dir: String);
var
  OldPath, NewPath, Rest, Entry: String;
  P: Integer;
begin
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

// Undo the owned Path entry recorded on an earlier install — exactly the
// recorded directory, whatever the current {app} is. The record is only
// cleared when the removal is confirmed: a failed registry write must not
// leave the entry behind with no record of it. A hand-added entry for the
// current {app} is never removed.
// Runs with the addtopath task unticked on install, and on uninstall.
procedure RemoveOwnedFromPath;
var
  Dir, Check: String;
begin
  if not PathOwnershipRecorded(Dir) then
    Exit;
  if not RegQueryStringValue(HKEY_CURRENT_USER, PathKey, PathValue, Check) then
  begin
    if RegValueExists(HKEY_CURRENT_USER, PathKey, PathValue) then
      // Path exists but can't be read as a string: the entry may still be
      // there, so keep the record for a later attempt.
      Log('HKCU\Environment\Path is not a readable string; keeping the PATH ownership record.')
    else
      // Path is gone, so the owned entry is too.
      ClearPathOwnership;
    Exit;
  end;
  if not PathContains(Check, Dir) then
  begin
    // The owned entry is already absent (removed by hand, or by us in an
    // earlier interrupted run). Nothing to remove; drop the record.
    ClearPathOwnership;
    Exit;
  end;
  RemoveFromPath(Dir);
  // Confirm by reading the value back; keep the record until the entry is
  // really gone. A missing Path means it's gone; an unreadable one doesn't.
  if RegQueryStringValue(HKEY_CURRENT_USER, PathKey, PathValue, Check) then
  begin
    if PathContains(Check, Dir) then
      Log('Removing the owned PATH entry failed; keeping the ownership record.')
    else
      ClearPathOwnership;
  end
  else if RegValueExists(HKEY_CURRENT_USER, PathKey, PathValue) then
    Log('HKCU\Environment\Path is not a readable string after removal; keeping the PATH ownership record.')
  else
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
