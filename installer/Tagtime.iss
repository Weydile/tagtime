[Setup]
AppId={{44DF9714-E723-40AC-A0A8-467EDFD9FD0B}
AppName=Tagtime
AppVersion={#AppVersion}
DefaultDirName={localappdata}\Programs\Tagtime
DefaultGroupName=Tagtime
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputBaseFilename=Tagtime-v{#AppVersion}-windows-x64-setup
SetupIconFile=..\assets\tagtime.ico
UninstallDisplayIcon={app}\Tagtime.exe
WizardStyle=modern

[Languages]
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "{#PayloadDir}\Tagtime.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\*-OFL.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\tagtime.sql"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\tagtime-update.sql"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Tagtime"; Filename: "{app}\Tagtime.exe"; WorkingDir: "{app}"
Name: "{userdesktop}\Tagtime"; Filename: "{app}\Tagtime.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\Tagtime.exe"; Description: "{cm:LaunchProgram,Tagtime}"; Flags: nowait postinstall skipifsilent
