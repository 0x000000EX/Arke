; Arke's installer (Inno Setup 6.7.4 or later; 6.6 brought dark mode).
;
;   iscc /DAppVersion=0.4.0 /DArch=x64 /DSourceExe=..\dist\arke-0.4.0.exe /O..\dist installer\arke.iss
;
; `cargo xtask build` runs this when Inno Setup is installed. It installs for the current user by
; default (%LOCALAPPDATA%\Programs\Arke, no administrator approval); the first dialog also offers
; "all users" (Program Files). Besides the files it only writes the uninstall entry Windows lists
; under Settings > Apps, and for all users Arke's COM class (see [Registry]).
;
; Arke's own updater runs a newer setup with /VERYSILENT /SUPPRESSMSGBOXES /NORESTART
; /NOREDIRECTIONGUARD, and /LAUNCH to start Arke again when it is done (with /BACKGROUND: in the
; background, no window). Without /LAUNCH (Arke was quit) nothing starts; the next start is the new
; version.
;
; RedirectionGuard (#406): Inno Setup 6.7.0 and later turn on this Windows mitigation for Setup,
; and a process with it can't follow junctions a standard user made (Scoop's `current`: os error
; 448). 6.7.0 to 6.7.3 pass it on to the Arke started by [Run], and so does 6.7.4 when Setup didn't
; have to ask for elevation, as in a per-user install; Arke then starts itself again through the
; desktop shell (crates/app/src/platform/windows/redirection_guard.rs). An update is per-user and
; silent, so the updater turns the mitigation off for it (/NOREDIRECTIONGUARD); an install started
; by hand keeps it.
; Uninstalling runs `arke.exe --uninstall --quiet` first, which undoes what Arke changed itself
; (the search service, "Open folders in Arke", saved passwords, its data folders). Settings are
; kept or removed as asked; /KEEPSETTINGS or /REMOVESETTINGS answer for the in-app "Remove Arke".
;
; When an update fails (#1723): Setup deletes the old arke.exe before the new one takes its name,
; and rolling back doesn't bring it back. So the old one is kept as arke.exe.kept until the new one is
; in place and starts; otherwise it goes back and is started again. If no arke.exe can be had at
; all, folders are handed back to File Explorer. Setup's log is kept as setup-failed.log beside
; Arke's own log, and the download's signature is renamed to .failed: no Arke runs a download
; without its signature, and one that knows the mark doesn't put that version in by itself again
; (crates/app/src/update.rs, `failed_setups`).

; 6.7.0 to 6.7.3 pass RedirectionGuard on to the programs [Run] starts (see above).
#if Ver < EncodeVer(6,7,4)
  #error Inno Setup 6.7.4 or later is needed (6.7.0 to 6.7.3 pass RedirectionGuard on to Arke, #406)
#endif

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef Arch
  #define Arch "x64"
#endif
; Previews only: /DWizardMode=light or dark; releases follow Windows (dynamic).
#ifndef WizardMode
  #define WizardMode "dynamic"
#endif
#ifndef SourceExe
  #error Pass /DSourceExe=<path to arke.exe>
#endif
#if Arch == "arm64"
  #define ArchSuffix "-arm64"
  #define ArchAllowed "arm64"
#else
  #define ArchSuffix ""
  #define ArchAllowed "x64compatible"
#endif

[Setup]
AppId={{3593FF9D-559F-4CAF-98F5-21A310C846D4}
AppName=Arke
AppVersion={#AppVersion}
AppVerName=Arke {#AppVersion}
AppPublisher=Arke contributors
AppPublisherURL=https://github.com/Koimsurai/Arke
AppSupportURL=https://github.com/Koimsurai/Arke/issues
AppUpdatesURL=https://github.com/Koimsurai/Arke/releases
VersionInfoVersion={#Copy(AppVersion, 1, Pos("-", AppVersion + "-") - 1)}
VersionInfoProductName=Arke
VersionInfoDescription=Arke setup
DefaultDirName={autopf}\Arke
DisableProgramGroupPage=yes
DisableReadyPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed={#ArchAllowed}
ArchitecturesInstallIn64BitMode={#ArchAllowed}
MinVersion=10.0.17763
OutputBaseFilename=arke-{#AppVersion}{#ArchSuffix}-setup
SetupIconFile=..\crates\app\assets\brand\arke.ico
UninstallDisplayIcon={app}\arke.exe
UninstallDisplayName=Arke
WizardStyle=modern {#WizardMode}
WizardSizePercent=100
WizardImageFile=wizard-100.bmp,wizard-125.bmp,wizard-150.bmp,wizard-175.bmp,wizard-200.bmp
WizardSmallImageFile=wizard-small-100.bmp,wizard-small-125.bmp,wizard-small-150.bmp,wizard-small-175.bmp,wizard-small-200.bmp
; Dynamic mode takes separate images for dark; the transparent ones work on both backgrounds.
WizardImageFileDynamicDark=wizard-100.bmp,wizard-125.bmp,wizard-150.bmp,wizard-175.bmp,wizard-200.bmp
WizardSmallImageFileDynamicDark=wizard-small-100.bmp,wizard-small-125.bmp,wizard-small-150.bmp,wizard-small-175.bmp,wizard-small-200.bmp
WizardImageAlphaFormat=defined
WizardImageStretch=no
WizardImageBackColor=$fbfbfb
WizardImageBackColorDynamicDark=$272727
Compression=lzma2/max
SolidCompression=yes
; Arke is asked to quit first (PrepareToInstall); whatever is left is closed by Windows.
CloseApplications=force
CloseApplicationsFilter=arke.exe
RestartApplications=no
; A log in the temp folder every time: an update runs unseen, and its log says why it failed.
SetupLogging=yes

; Traditional and Simplified Chinese when this Inno Setup has them (they ship as unofficial
; translations in some versions).
#define ZhTw FileExists(CompilerPath + "Languages\ChineseTraditional.isl")
#define ZhCn FileExists(CompilerPath + "Languages\ChineseSimplified.isl")

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
#if ZhTw
Name: "zhtw"; MessagesFile: "compiler:Languages\ChineseTraditional.isl"
#endif
#if ZhCn
Name: "zhcn"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"
#endif

[Messages]
; The tasks page starts the install (no Ready page), and its button says so.
en.SelectTasksLabel2=Select the additional tasks you would like Setup to perform while installing [name], then click Install.
#if Arch == "arm64"
; What Setup says on a PC `ArchitecturesAllowed` leaves out (a Windows too old has a message of its
; own). Its usual text blames the version of Windows (#1507).
en.WindowsVersionNotSupported=This is the ARM64 version of Arke, for Windows PCs with an ARM processor. This PC needs the other one: arke-setup.exe, on the same download page.
#if ZhTw
zhtw.WindowsVersionNotSupported=這是 Arke 的 ARM64 版，給使用 ARM 處理器的 Windows 電腦。這台電腦要用另一個安裝檔：同一個下載頁的 arke-setup.exe。
#endif
#if ZhCn
zhcn.WindowsVersionNotSupported=这是 Arke 的 ARM64 版，给使用 ARM 处理器的 Windows 电脑。这台电脑要用另一个安装包：同一个下载页的 arke-setup.exe。
#endif
#endif

[CustomMessages]
en.KeepSettings=Keep your Arke settings, pinned folders and workspaces for next time?
#if ZhTw
zhtw.KeepSettings=要保留 Arke 的設定、釘選的資料夾和工作區，下次安裝時繼續使用嗎？
#endif
#if ZhCn
zhcn.KeepSettings=要保留 Arke 的设置、固定的文件夹和工作区，下次安装时继续使用吗？
#endif

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; DestName: "arke.exe"; Flags: ignoreversion; AfterInstall: CheckNew

[UninstallDelete]
; Left by a failed update whose files couldn't be put back.
Type: files; Name: "{app}\arke.exe.kept"

[Icons]
; The installed copy's AppUserModelID (`crates/platform/src/windows/app_id.rs`): pinned from
; these, Arke shares the taskbar button of its windows (#589).
Name: "{autoprograms}\Arke"; Filename: "{app}\arke.exe"; AppUserModelID: "Koimsurai.Arke"
Name: "{autodesktop}\Arke"; Filename: "{app}\arke.exe"; AppUserModelID: "Koimsurai.Arke"; Tasks: desktopicon

[Registry]
; All users only (#451): "Open folders in Arke" points folders at Arke's COM class from HKCU, but a
; program running as administrator doesn't read per-user COM classes, so it got "Class not
; registered". The class in HKLM lets it reach Arke; RunAs "Interactive User" makes COM start
; arke.exe as the signed-in user, never as administrator. On its own (the setting off) nothing uses
; it. Uninstalling deletes both keys.
Root: HKLM; Subkey: "Software\Classes\CLSID\{{8F3B6C21-4E7A-4D2B-9C5E-A1D04F7E3340}"; ValueType: string; ValueName: ""; ValueData: "Arke"; Flags: uninsdeletekey; Check: IsAdminInstallMode
Root: HKLM; Subkey: "Software\Classes\CLSID\{{8F3B6C21-4E7A-4D2B-9C5E-A1D04F7E3340}"; ValueType: string; ValueName: "AppID"; ValueData: "{{8F3B6C21-4E7A-4D2B-9C5E-A1D04F7E3340}"; Check: IsAdminInstallMode
Root: HKLM; Subkey: "Software\Classes\CLSID\{{8F3B6C21-4E7A-4D2B-9C5E-A1D04F7E3340}\LocalServer32"; ValueType: string; ValueName: ""; ValueData: """{app}\arke.exe"""; Check: IsAdminInstallMode
Root: HKLM; Subkey: "Software\Classes\AppID\{{8F3B6C21-4E7A-4D2B-9C5E-A1D04F7E3340}"; ValueType: string; ValueName: "RunAs"; ValueData: "Interactive User"; Flags: uninsdeletekey; Check: IsAdminInstallMode

[Run]
; Each Arke started here says so (`--from-setup`, and 0 in `--after-update 0`): it starts itself
; again through the desktop shell, or the programs it opens stay tied to Setup (#414).
Filename: "{app}\arke.exe"; Parameters: "--from-setup"; Description: "{cm:LaunchProgram,Arke}"; Flags: nowait postinstall skipifsilent runasoriginaluser
; After an update Arke reopens the tabs that were open (`--after-update`; 0: the old process is
; already gone, there is nothing to wait for).
Filename: "{app}\arke.exe"; Parameters: "--after-update 0"; Check: LaunchAfterUpdate; Flags: nowait runasoriginaluser
; Updated while Arke ran in the background with no window open: back in the background.
Filename: "{app}\arke.exe"; Parameters: "--from-setup --background"; Check: LaunchInBackground; Flags: nowait runasoriginaluser

[Code]
const
  UninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{3593FF9D-559F-4CAF-98F5-21A310C846D4}_is1';
  { Setup's exit code when the old version is back although the files went in. }
  ExitPutBack = 100;

var
  KeepSettings: Boolean;
  { The program file, the copy kept of it while it is replaced ('' without one), and the version
    Windows lists for it. }
  Exe, Kept, KeptVersion: String;
  { The new program file is in place and starts. }
  Installed: Boolean;
  { [Run] starts whatever arke.exe is there, the old one too. }
  StartedByRun: Boolean;

function CreateHardLink(Name, Existing: String; Security: UINT_PTR): Boolean;
  external 'CreateHardLinkW@kernel32.dll stdcall setuponly';

function HasParam(Name: String): Boolean;
begin
  Result := Pos(Uppercase(Name), Uppercase(GetCmdTail)) > 0;
end;

{ Arke's updater passes /LAUNCH so the new version starts when the silent update is done. }
function LaunchAfterUpdate: Boolean;
begin
  Result := WizardSilent and HasParam('/LAUNCH') and not HasParam('/BACKGROUND');
end;

{ /LAUNCH /BACKGROUND: Arke ran in the background with no window, and goes back to that. }
function LaunchInBackground: Boolean;
begin
  Result := WizardSilent and HasParam('/LAUNCH') and HasParam('/BACKGROUND');
end;

{ Without the Ready page, the page before it starts the install: say so on its button. }
procedure CurPageChanged(CurPageID: Integer);
begin
  if CurPageID = wpSelectTasks then
    WizardForm.NextButton.Caption := SetupMessage(msgButtonInstall);
end;

{ Keeps the program file there is as arke.exe.kept: a second name for the same file where the disk
  has them (nothing is copied, and the program may be running), else a copy. Not arke.exe.old:
  every Arke that starts deletes that one, and opening a folder can start one meanwhile. False
  when there is a program file and it couldn't be kept. }
function KeepOld: Boolean;
var
  Old: String;
begin
  Result := True;
  Old := Exe + '.kept';
  if FileExists(Exe) then
  begin
    DeleteFile(Old);
    Result := CreateHardLink(Old, Exe, 0);
    if not Result then
      Result := FileCopy(Exe, Old, False);
  end;
  { Without a program file: what an earlier failed update left, if anything. }
  if FileExists(Old) then
    Kept := Old;
  Log(Format('The old version is kept: %d (%s)', [Ord(Result), Kept]));
end;

{ Puts the old program file back when there is none. The name can stay taken for a moment after the
  old file was deleted (a program that still has it open), so this tries for a while. Returns
  whether there is a program file now. }
function PutOldBack: Boolean;
var
  I: Integer;
begin
  Result := FileExists(Exe);
  if Result or (Kept = '') then
    Exit;
  for I := 1 to 20 do
  begin
    Result := RenameFile(Kept, Exe) or FileCopy(Kept, Exe, True);
    if Result then
      Break;
    Sleep(500);
  end;
  Log(Format('The old version is back: %d', [Ord(Result)]));
end;

{ Deletes `Key`\command when it starts this program file, and the keys above it once they are
  empty (an empty one hides Windows' own), up to but not including `Top`. }
procedure HandBack(Key, Top: String);
var
  Command: String;
begin
  if not RegQueryStringValue(HKCU, Key + '\command', '', Command) then
    Exit;
  if Pos(Lowercase('"' + Exe + '"'), Lowercase(Command)) <> 1 then
    Exit;
  RegDeleteKeyIncludingSubkeys(HKCU, Key + '\command');
  while (CompareText(Key, Top) <> 0) and RegDeleteKeyIfEmpty(HKCU, Key) do
    Key := ExtractFileDir(Key);
  Log('Handed back to File Explorer: ' + Key);
end;

{ No Arke is left to open folders with: File Explorer opens them again, and Win+E. What
  `arke --restore-explorer` does, for when there is no program to run
  (crates/core/src/folder_handler.rs). The setting and Arke's own record of what was there before
  stay, so an Arke installed later takes folders over again. }
procedure HandFoldersBack;
begin
  HandBack('Software\Classes\Folder\shell\open', 'Software\Classes\Folder');
  HandBack('Software\Classes\Folder\shell\explore', 'Software\Classes\Folder');
  HandBack('Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow',
    'Software\Classes\CLSID');
end;

{ Keep the old version, then ask a running Arke to quit before its exe is replaced. Nothing
  happens when none is running. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  Result := '';
  Exe := ExpandConstant('{app}\arke.exe');
  if not RegQueryStringValue(HKA, UninstallKey, 'DisplayVersion', KeptVersion) then
    KeptVersion := '';
  { An update without a way back doesn't start: the Arke that runs stays as it is. Someone
    installing by hand sees what happens and goes on. }
  if not KeepOld and WizardSilent then
  begin
    Result := 'The installed version could not be kept.';
    Exe := '';
    Exit;
  end;
  if FileExists(Exe) then
  begin
    { Returns once Arke is gone (up to 10 s); whatever is left is closed by Windows. }
    Exec(Exe, '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code);
  end;
end;

{ The new program file is in (before [Run]). The old one goes only when the new one is there and
  starts: security software may delete it or keep it from starting. }
procedure CheckNew;
var
  Code: Integer;
begin
  StartedByRun := True;
  if Kept = '' then
  begin
    Installed := FileExists(Exe);
    Exit;
  end;
  Installed := Exec(Exe, '--version', '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
  if not Installed then
  begin
    Log(Format('The new version does not start: %d', [Code]));
    DeleteFile(Exe);
    PutOldBack;
    { By hand: the last page says Arke was installed. }
    if not WizardSilent then
      MsgBox(SetupMessage(msgSetupAborted), mbError, MB_OK);
  end;
end;

{ What is done after a failure, with the old version back or not. }
procedure AfterFailure(Back: Boolean);
var
  Code: Integer;
  Source, Arguments: String;
begin
  { Arke would find the download again and put it in by itself, over and over. The file itself is
    in use while Setup runs. }
  Source := ExpandConstant('{srcexe}');
  if Pos('\arke\updates\', Lowercase(Source)) > 0 then
  begin
    DeleteFile(Source + '.failed');
    RenameFile(Source + '.minisig', Source + '.failed');
  end;
  { Windows' list of apps got the new version's number when the files went in. }
  if Back and (KeptVersion <> '') then
    RegWriteStringValue(HKA, UninstallKey, 'DisplayVersion', KeptVersion);
  if not Back then
    HandFoldersBack
  else if not StartedByRun and WizardSilent and HasParam('/LAUNCH') then
  begin
    Arguments := '--after-update 0';
    if HasParam('/BACKGROUND') then
      Arguments := '--from-setup --background';
    ExecAsOriginalUser(Exe, Arguments, '', SW_SHOWNORMAL, ewNoWait, Code);
  end;
  Log(Format('Arke was not installed. The version from before is there: %d', [Ord(Back)]));
  if DirExists(ExpandConstant('{localappdata}\Arke')) then
    FileCopy(ExpandConstant('{log}'), ExpandConstant('{localappdata}\Arke\setup-failed.log'), False);
end;

{ The last thing Setup does, after a failure and a cancel too. }
procedure DeinitializeSetup;
var
  Back: Boolean;
begin
  if Exe = '' then
    Exit;
  { Looked at again: the new one may be gone by now, before or after [Run] tried to start it. }
  if not FileExists(Exe) then
  begin
    Installed := False;
    StartedByRun := False;
  end;
  Back := PutOldBack;
  if Installed and Back and FileExists(Kept) then
    DeleteFile(Kept);
  if not Installed or not Back then
    AfterFailure(Back);
end;

function GetCustomSetupExitCode: Integer;
begin
  Result := 0;
  if not Installed then
    Result := ExitPutBack;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Params: String;
  Code, I: Integer;
begin
  if CurUninstallStep = usUninstall then
  begin
    if HasParam('/KEEPSETTINGS') then
      KeepSettings := True
    else if HasParam('/REMOVESETTINGS') then
      KeepSettings := False
    else if UninstallSilent then
      KeepSettings := True
    else
      KeepSettings := MsgBox(CustomMessage('KeepSettings'), mbConfirmation, MB_YESNO) = IDYES;
    Params := '--uninstall --quiet';
    if KeepSettings then
      Params := Params + ' --keep-settings';
    Exec(ExpandConstant('{app}\arke.exe'), Params, '', SW_HIDE, ewWaitUntilTerminated, Code);
    { Arke has quit, but Windows may hold its exe a moment longer: wait until it can go. }
    for I := 1 to 30 do
    begin
      if not FileExists(ExpandConstant('{app}\arke.exe')) then
        Break;
      if DeleteFile(ExpandConstant('{app}\arke.exe')) then
        Break;
      Sleep(500);
    end;
  end;
  { There was no arke.exe to undo it (#1723): folders would stay with a program that is gone. }
  if CurUninstallStep = usPostUninstall then
  begin
    Exe := ExpandConstant('{app}\arke.exe');
    if not FileExists(Exe) then
      HandFoldersBack;
  end;
end;
