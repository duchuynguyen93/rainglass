#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
; AppId cố định: bản cài sau ghi đè bản trước. Không đổi GUID này.
AppId={{6F6E9D41-2ADA-4CD6-9ADA-D4EADCBC316C}
AppName=Rainglass
AppVersion={#AppVersion}
AppPublisher=duchuynguyen93
AppPublisherURL=https://github.com/duchuynguyen93/rainglass
DefaultDirName={autopf}\Rainglass
DefaultGroupName=Rainglass
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile=..\crates\app\assets\icon\rainglass.ico
UninstallDisplayIcon={app}\rainglass.exe
OutputDir=..\dist
OutputBaseFilename=rainglass-{#AppVersion}-windows-x64-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\target\release\rainglass.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Rainglass"; Filename: "{app}\rainglass.exe"
Name: "{autoprograms}\Rainglass (performance test)"; Filename: "{app}\rainglass.exe"; Parameters: "--stats"
Name: "{autodesktop}\Rainglass"; Filename: "{app}\rainglass.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\rainglass.exe"; Description: "{cm:LaunchProgram,Rainglass}"; Flags: nowait postinstall skipifsilent
