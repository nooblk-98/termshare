; Inno Setup script. Build: iscc /DAppVersion=1.2.3 installer\termshare.iss
#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif

[Setup]
AppId={{7D2C4B9E-3A61-4F58-9B0E-2C8D5A1F6E34}
AppName=termshare
AppVersion={#AppVersion}
AppVerName=termshare {#AppVersion}
AppPublisher=termshare
DefaultDirName={localappdata}\Programs\termshare
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=Output
#ifdef Arm64
OutputBaseFilename=termshare-setup-{#AppVersion}-arm64
#else
OutputBaseFilename=termshare-setup-{#AppVersion}
#endif
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\termshare.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
; /DArm64: the program was built on Windows on ARM and runs only there.
#ifdef Arm64
ArchitecturesAllowed=arm64
ArchitecturesInstallIn64BitMode=arm64
#else
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
#endif
CloseApplications=yes

[Tasks]
Name: "desktopicon"; Description: "Create a &desktop shortcut"; GroupDescription: "Additional shortcuts:"; Flags: unchecked

[Files]
Source: "..\target\release\termshare.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\termshare-ssh.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\icon.png"; DestDir: "{app}"; Flags: ignoreversion

[Registry]
; The name and picture Windows shows on notifications (see APP_ID in src\notify.rs).
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\io.github.nooblk98.termshare"; ValueType: string; ValueName: "DisplayName"; ValueData: "TermShare"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\io.github.nooblk98.termshare"; ValueType: string; ValueName: "IconUri"; ValueData: "{app}\icon.png"

[Icons]
Name: "{autoprograms}\termshare"; Filename: "{app}\termshare.exe"
Name: "{autodesktop}\termshare"; Filename: "{app}\termshare.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\termshare.exe"; Description: "Launch termshare"; Flags: nowait postinstall skipifsilent
Filename: "{app}\termshare.exe"; Flags: nowait; Check: IsRelaunch

[Code]
function IsRelaunch: Boolean;
begin
  Result := ExpandConstant('{param:RELAUNCH|0}') = '1';
end;

function SetupMarker: String;
begin
  Result := ExpandConstant('{%TEMP}\termshare-setup-active');
end;

function InitializeSetup: Boolean;
begin
  SaveStringToFile(SetupMarker, 'termshare Setup is closing the app', False);
  Result := True;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  SaveStringToFile(SetupMarker, 'termshare Setup is closing the app', False);
  Result := '';
end;

procedure DeinitializeSetup;
begin
  DeleteFile(SetupMarker);
end;
