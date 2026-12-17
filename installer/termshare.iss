; Inno Setup script. Build: iscc /DAppVersion=1.2.3 installer\termshare.iss
#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif

[Setup]
AppId={{B6B6C5A0-6F0B-4E57-9C77-5E4D2A7D1F11}
AppName=termshare
AppVersion={#AppVersion}
AppVerName=termshare {#AppVersion}
AppPublisher=termshare
DefaultDirName={autopf}\termshare
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir=Output
OutputBaseFilename=termshare-setup-{#AppVersion}
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\termshare.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=yes

[Tasks]
Name: "desktopicon"; Description: "Create a &desktop shortcut"; GroupDescription: "Additional shortcuts:"; Flags: unchecked

[Files]
Source: "..\target\release\termshare.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\termshare"; Filename: "{app}\termshare.exe"
Name: "{autodesktop}\termshare"; Filename: "{app}\termshare.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\termshare.exe"; Description: "Launch termshare"; Flags: nowait postinstall skipifsilent
