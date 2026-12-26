; The setup wizard. Build the program first, then: ISCC installer\rustbush.iss  (Inno Setup 7)
; It installs for the current user only, so Windows never asks for an administrator.
#define Exe "..\target\release\rustbush.exe"
#define Version GetVersionNumbersString(Exe)
#define Version Copy(Version, 1, RPos(".", Version) - 1)

[Setup]
AppId={{8C1B7E52-3F0D-4B7A-9E64-5A2D90C7F1B3}
AppName=RustBush
AppVersion={#Version}
AppVerName=RustBush {#Version}
AppPublisher=RustBush
AppPublisherURL=https://github.com/amine-fatnassi/RustBush
AppSupportURL=https://github.com/amine-fatnassi/RustBush/issues
AppUpdatesURL=https://github.com/amine-fatnassi/RustBush/releases/latest
VersionInfoVersion={#Version}
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\RustBush
DisableProgramGroupPage=yes
DisableWelcomePage=no
DisableDirPage=no
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
WizardStyle=modern dark
WizardImageFile=side.png
WizardSmallImageFile=small.png
SetupIconFile=..\assets\rustbush.ico
UninstallDisplayIcon={app}\RustBush.exe
UninstallDisplayName=RustBush
Compression=lzma2/max
SolidCompression=yes
CloseApplications=no
OutputDir=..\target\installer
OutputBaseFilename=RustBush-Setup-{#Version}

[Messages]
WelcomeLabel2=This installs [name/ver], a light companion for League of Legends.%n%nIf RustBush is running, Setup closes it first. Your settings and playstyles are kept.

[Tasks]
Name: desktop; Description: "Put a shortcut on the desktop"
Name: autostart; Description: "Start RustBush with Windows, in the tray"; Flags: unchecked

[Files]
Source: "{#Exe}"; DestDir: "{app}"; DestName: "RustBush.exe"; Flags: ignoreversion
Source: "..\assets\fonts\*.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\RustBush"; Filename: "{app}\RustBush.exe"
Name: "{autodesktop}\RustBush"; Filename: "{app}\RustBush.exe"; Tasks: desktop

[Run]
Filename: "{app}\RustBush.exe"; Description: "Open RustBush"; Flags: nowait postinstall skipifsilent

[Code]
const
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';

var
  Asked: Boolean;

{ The tray, its windows and a copy started from elsewhere are all RustBush.exe. }
procedure CloseRustBush;
var
  Code: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM RustBush.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Sleep(300);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  CloseRustBush;
  Result := '';
end;

{ RustBush's own settings have the same switch, so show how it stands now. }
procedure CurPageChanged(Page: Integer);
begin
  if (Page = wpSelectTasks) and not Asked and not WizardSilent then begin
    Asked := True;
    if RegValueExists(HKCU, RunKey, 'RustBush') then
      WizardSelectTasks('autostart')
    else
      WizardSelectTasks('!autostart');
  end;
end;

procedure CurStepChanged(Step: TSetupStep);
begin
  if Step = ssPostInstall then begin
    { A silent update leaves the choice alone, but points it at this copy. }
    if WizardIsTaskSelected('autostart') or (WizardSilent and RegValueExists(HKCU, RunKey, 'RustBush')) then
      RegWriteStringValue(HKCU, RunKey, 'RustBush', '"' + ExpandConstant('{app}\RustBush.exe') + '" --background')
    else
      RegDeleteValue(HKCU, RunKey, 'RustBush');
  end;
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
begin
  if Step = usUninstall then begin
    CloseRustBush;
    RegDeleteValue(HKCU, RunKey, 'RustBush');
  end;
  if (Step = usPostUninstall) and not UninstallSilent then
    if MsgBox('Delete your RustBush settings and playstyles too?', mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      DelTree(ExpandConstant('{localappdata}\RustBush'), True, True, True);
end;
