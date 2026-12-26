; Inno Setup 6 installer script for Zalo (Windows x64 user-level install — zero UAC required)
; Installed into %LOCALAPPDATA%\Programs\Zalo so the built-in Rust auto-updater can swap binaries
; seamlessly without Administrator elevation prompts.

#ifndef MyAppVersion
  #define MyAppVersion "1.0.1"
#endif

[Setup]
AppId={{8E94C33A-6D82-4B79-9F45-3B19D4E8A710}
AppName=Zalo
AppVersion={#MyAppVersion}
AppVerName=Zalo {#MyAppVersion}
AppPublisher=nhdien07122012/zalo-mod (GPL-3.0)
AppPublisherURL=https://github.com/nhdien07122012/zalo-mod
AppSupportURL=https://github.com/nhdien07122012/zalo-mod/issues
AppUpdatesURL=https://github.com/nhdien07122012/zalo-mod/releases
DefaultDirName={autopf}\Zalo
DefaultGroupName=Zalo
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\..\dist
OutputBaseFilename=Zalux-Setup-x64
SetupIconFile=..\..\assets\zalux.ico
UninstallDisplayIcon={app}\zalux-r.exe
UninstallDisplayName=Zalo
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\..\target\release\zalux-r.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\zalux.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\zalux.png"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Zalo"; Filename: "{app}\zalux-r.exe"; IconFilename: "{app}\zalux.ico"
Name: "{autodesktop}\Zalo"; Filename: "{app}\zalux-r.exe"; IconFilename: "{app}\zalux.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\zalux-r.exe"; Description: "{cm:LaunchProgram,Zalo}"; Flags: nowait postinstall skipifsilent
