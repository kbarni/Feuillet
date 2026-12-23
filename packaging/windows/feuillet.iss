; Inno Setup script. Build the release binaries first, then: ISCC.exe /DVersion=0.0.1 packaging\windows\feuillet.iss
#ifndef Version
  #error Pass the version: /DVersion=x.y.z
#endif

[Setup]
; The AppId ties updates and the uninstaller to earlier installs: never change it.
AppId={{D6F3B0B4-6C1C-4B7E-9B55-2F0B5B0C7A41}
AppName=Feuillet
AppVersion={#Version}
AppPublisher=Feuillet
AppPublisherURL=https://github.com/kbarni/Feuillet
AppSupportURL=https://github.com/kbarni/Feuillet/issues
SourceDir=..\..
OutputDir=dist
OutputBaseFilename=Feuillet-{#Version}-x86_64-setup
SetupIconFile=crates\gui\assets\feuillet.ico
UninstallDisplayIcon={app}\feuillet.ico
LicenseFile=LICENSE
; For the current user by default, without administrator rights; the user may choose all users.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog commandline
DefaultDirName={autopf}\Feuillet
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
ChangesAssociations=yes
WizardStyle=modern

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "target\release\feuillet.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "target\release\feuillet-tui.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "target\release\feuillet-cli.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "crates\gui\assets\feuillet.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "PRIVACY.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Feuillet"; Filename: "{app}\feuillet.exe"; IconFilename: "{app}\feuillet.ico"
Name: "{autoprograms}\Feuillet (terminal)"; Filename: "{app}\feuillet-tui.exe"; IconFilename: "{app}\feuillet.ico"
Name: "{autodesktop}\Feuillet"; Filename: "{app}\feuillet.exe"; IconFilename: "{app}\feuillet.ico"; Tasks: desktopicon

[Registry]
; Offers Feuillet under "Open with" for .md files; the user's default program stays as it is.
Root: HKA; Subkey: "Software\Classes\.md\OpenWithProgids"; ValueType: string; ValueName: "Feuillet.md"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Feuillet.md"; ValueType: string; ValueName: ""; ValueData: "Markdown"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Feuillet.md\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\feuillet.ico"
Root: HKA; Subkey: "Software\Classes\Feuillet.md\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\feuillet.exe"" ""%1"""

[Run]
Filename: "{app}\feuillet.exe"; Description: "{cm:LaunchProgram,Feuillet}"; Flags: nowait postinstall skipifsilent
