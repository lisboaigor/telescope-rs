; The installer of Windows. For the user who runs it, without asking for an administrator.
;   iscc /DVersion=1.2.3 /DSource=<folder of the package> /DOut=<folder> tscope.iss
[Setup]
AppId={{6F0C6C1E-6B7D-4E0B-9E2A-7C9F0A4B5D31}
AppName=telescope-rs
AppVersion={#Version}
AppPublisher=Igor Lisboa
AppPublisherURL=https://github.com/lisboaigor/telescope-rs
DefaultDirName={autopf}\telescope-rs
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
ChangesEnvironment=yes
OutputDir={#Out}
OutputBaseFilename=telescope-rs-v{#Version}-x86_64-setup
Compression=lzma2
SolidCompression=yes

[Files]
Source: "{#Source}\*"; DestDir: "{app}"; Flags: recursesubdirs

[Code]
const Environment = 'Environment';

function Folders(): string;
begin
  if not RegQueryStringValue(HKCU, Environment, 'Path', Result) then
    Result := '';
end;

procedure CurStepChanged(Step: TSetupStep);
var Path, Own: string;
begin
  if Step <> ssPostInstall then exit;
  Path := Folders();
  Own := ExpandConstant('{app}');
  if Pos(';' + Uppercase(Own) + ';', ';' + Uppercase(Path) + ';') > 0 then exit;
  if (Path <> '') and (Path[Length(Path)] <> ';') then Path := Path + ';';
  RegWriteExpandStringValue(HKCU, Environment, 'Path', Path + Own);
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var Path, Own: string; At: Integer;
begin
  if Step <> usPostUninstall then exit;
  Path := ';' + Folders() + ';';
  Own := ';' + ExpandConstant('{app}') + ';';
  At := Pos(Uppercase(Own), Uppercase(Path));
  if At = 0 then exit;
  Delete(Path, At, Length(Own) - 1);
  Path := Copy(Path, 2, Length(Path) - 2);
  RegWriteExpandStringValue(HKCU, Environment, 'Path', Path);
end;
