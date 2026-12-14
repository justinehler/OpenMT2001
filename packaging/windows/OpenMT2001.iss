; Built by Inno Setup 6.7.1 from the validated portable package.
; Reference: https://jrsoftware.org/ishelp/
#ifndef PackageDir
  #error PackageDir must name the extracted portable package
#endif
#ifndef AppVersion
  #error AppVersion must be the version the packaged engine reports
#endif
#ifndef AppNumericVersion
  #error AppNumericVersion must be the major.minor.patch part of AppVersion
#endif
#ifndef AppCommit
  #error AppCommit must contain the full packaged commit
#endif

[Setup]
AppId={{6C34695D-EAC4-4E19-BDAA-FC1F15416873}
AppName=OpenMT2001
AppVersion={#AppVersion}
AppVerName=OpenMT2001 {#AppVersion} (commit {#AppCommit})
AppPublisher=OpenMT2001 contributors
AppPublisherURL=https://github.com/justinehler/OpenMT2001
AppSupportURL=https://github.com/justinehler/OpenMT2001/issues
VersionInfoVersion={#AppNumericVersion}
VersionInfoTextVersion={#AppVersion} (commit {#AppCommit})
VersionInfoProductName=OpenMT2001
VersionInfoProductVersion={#AppNumericVersion}
VersionInfoProductTextVersion={#AppVersion} (commit {#AppCommit})
VersionInfoCompany=OpenMT2001 contributors
VersionInfoDescription=OpenMT2001 Setup
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
DefaultDirName={code:DefaultInstallDir}
DefaultGroupName=OpenMT2001
AllowNoIcons=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputBaseFilename=openmt2001-windows-x86_64-setup
SetupIconFile=OpenMT2001.ico
UninstallDisplayIcon={app}\OpenMT2001.ico
UninstallDisplayName=OpenMT2001
CloseApplications=yes
RestartApplications=no
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
; Unsigned. A SignTool directive can be added here when a certificate exists.

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
; The workflow validates the archive's complete allowlist before extraction.
Source: "{#PackageDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "OpenMT2001.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\OpenMT2001"; Filename: "{app}\openmt2001.exe"; WorkingDir: "{app}"; IconFilename: "{app}\OpenMT2001.ico"
Name: "{group}\Start guide"; Filename: "{app}\START HERE.txt"
Name: "{group}\Uninstall OpenMT2001"; Filename: "{uninstallexe}"
Name: "{autodesktop}\OpenMT2001"; Filename: "{app}\openmt2001.exe"; WorkingDir: "{app}"; IconFilename: "{app}\OpenMT2001.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\openmt2001.exe"; Description: "Run OpenMT2001"; WorkingDir: "{app}"; Flags: nowait postinstall skipifsilent

; Never delete {app} recursively: Inno's uninstall log owns installed files.
; Inno decides an uninstall-delete Check at INSTALL time, so an opt-in made in the uninstaller can never
; be honoured there. The opt-in data removal is done in CurUninstallStepChanged instead (see [Code]).

[Code]
var
  RemoveUserData: Boolean;

function DefaultInstallDir(Param: String): String;
begin
  if IsAdminInstallMode then
    Result := ExpandConstant('{autopf}\OpenMT2001')
  else
    Result := ExpandConstant('{localappdata}\Programs\OpenMT2001');
end;

function ShouldRemoveUserData: Boolean;
begin
  Result := RemoveUserData and not UninstallSilent;
end;

function InitializeUninstall: Boolean;
var
  Dialog: TSetupForm;
  Explanation: TNewStaticText;
  DeleteData: TNewCheckBox;
  ContinueButton, CancelButton: TNewButton;
begin
  RemoveUserData := False;
  Result := True;
  if UninstallSilent then
    Exit;

  Dialog := CreateCustomForm(560, 230, True, True);
  try
    Dialog.Caption := 'Uninstall OpenMT2001';
    Explanation := TNewStaticText.Create(Dialog);
    Explanation.Parent := Dialog;
    Explanation.AutoSize := False;
    Explanation.WordWrap := True;
    Explanation.SetBounds(ScaleX(16), ScaleY(16), ScaleX(528), ScaleY(124));
    Explanation.Caption := 'Your saves, configuration and imported game data are kept by default.' + #13#10 + #13#10 +
      'The checkbox below permanently deletes this Windows user''s OpenMT2001 data in:' + #13#10 +
      ExpandConstant('{userappdata}\OpenMT2001') + #13#10 +
      ExpandConstant('{localappdata}\OpenMT2001') + #13#10 +
      'Original files and imports in other folders are always left alone.';

    DeleteData := TNewCheckBox.Create(Dialog);
    DeleteData.Parent := Dialog;
    DeleteData.Caption := 'Also delete my saves, configuration and imported game data';
    DeleteData.Checked := False;
    DeleteData.SetBounds(ScaleX(16), ScaleY(148), ScaleX(528), ScaleY(24));

    ContinueButton := TNewButton.Create(Dialog);
    ContinueButton.Parent := Dialog;
    ContinueButton.Caption := 'Continue';
    ContinueButton.Default := True;
    ContinueButton.ModalResult := mrOk;
    ContinueButton.SetBounds(ScaleX(344), ScaleY(190), ScaleX(96), ScaleY(26));
    CancelButton := TNewButton.Create(Dialog);
    CancelButton.Parent := Dialog;
    CancelButton.Caption := 'Cancel';
    CancelButton.Cancel := True;
    CancelButton.ModalResult := mrCancel;
    CancelButton.SetBounds(ScaleX(448), ScaleY(190), ScaleX(96), ScaleY(26));

    Result := Dialog.ShowModal = mrOk;
    if Result then
      RemoveUserData := DeleteData.Checked;
  finally
    Dialog.Free;
  end;
end;

// Removes one per-user data folder. The path is always the expanded constant {userappdata} or
// {localappdata} plus the fixed name OpenMT2001, never a value read from a config file or the registry,
// and the call refuses an empty path or one that does not end in \OpenMT2001.
procedure RemoveUserDataFolder(Folder: String);
begin
  if (Length(Folder) > Length('\OpenMT2001')) and
     (CompareText(Copy(Folder, Length(Folder) - Length('\OpenMT2001') + 1, Length('\OpenMT2001')), '\OpenMT2001') = 0) and
     DirExists(Folder) then
    DelTree(Folder, True, True, True);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  // Only the uninstalling Windows user's data, only after the interactive opt-in checkbox.
  // An all-users uninstall therefore never touches other users' folders.
  if (CurUninstallStep = usPostUninstall) and ShouldRemoveUserData then
  begin
    RemoveUserDataFolder(ExpandConstant('{userappdata}\OpenMT2001'));
    RemoveUserDataFolder(ExpandConstant('{localappdata}\OpenMT2001'));
  end;
end;
