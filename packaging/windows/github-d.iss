#ifndef MyAppVersion
  #define MyAppVersion "2.0.0"
#endif

[Setup]
AppId={{8D6B2A1E-9C4D-4F3A-B2E1-5D8A1C7F4E20}
AppName=GitHub-d
AppVersion={#MyAppVersion}
AppPublisher=GitHub-d Contributors
AppPublisherURL=https://github.com/mossls-studio/GitHub-d
AppSupportURL=https://github.com/mossls-studio/GitHub-d/issues
DefaultDirName={localappdata}\Programs\GitHub-d
DefaultGroupName=GitHub-d
AllowNoIcons=yes
LicenseFile=..\..\LICENSE
OutputDir=..\..\dist
OutputBaseFilename=github-d-{#MyAppVersion}-windows-x86_64-setup
SetupIconFile=..\..\assets\github.ico
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayIcon={app}\github-d.exe

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\..\target\release\github-d.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\github.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.zh-CN.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\GitHub-d"; Filename: "{app}\github-d.exe"; IconFilename: "{app}\github.ico"
Name: "{autodesktop}\GitHub-d"; Filename: "{app}\github-d.exe"; IconFilename: "{app}\github.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\github-d.exe"; Description: "{cm:LaunchProgram,GitHub-d}"; Flags: nowait postinstall skipifsilent
