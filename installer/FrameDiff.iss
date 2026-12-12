#define AppVersion GetFileProductVersion("..\target\release\framediff.exe")

[Setup]
AppId={{55B2ABF1-668A-42F9-A6FD-51826262B871}
AppName=FrameDiff
AppVersion={#AppVersion}
AppVerName=FrameDiff {#AppVersion}
VersionInfoVersion={#AppVersion}
VersionInfoTextVersion={#AppVersion}
VersionInfoProductVersion={#AppVersion}
VersionInfoProductTextVersion={#AppVersion}
VersionInfoProductName=FrameDiff
VersionInfoDescription=FrameDiff Setup
DefaultDirName={localappdata}\Programs\FrameDiff
DefaultGroupName=FrameDiff
PrivilegesRequired=lowest
MinVersion=10.0
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DisableWelcomePage=no
DisableDirPage=no
DisableProgramGroupPage=yes
DisableReadyPage=no
SetupIconFile=..\assets\icon\Icon1.ico
UninstallDisplayIcon={app}\FrameDiff.ico
UninstallDisplayName=FrameDiff
OutputDir=output
OutputBaseFilename=FrameDiff-Setup
Compression=lzma2/max
SolidCompression=yes
CloseApplications=yes
RestartApplications=no
WizardStyle=modern dark hidebevels includetitlebar
WizardStyleFile=assets\framediff-dark.vsf
WizardBackColor=#18181B
WizardBackImageFile=assets\framediff-wizard-2x.bmp,assets\framediff-wizard.bmp
WizardImageFile=
WizardSmallImageFile=
WizardImageStretch=yes
WizardSizePercent=135

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Additional shortcuts:"; Flags: unchecked

[Files]
Source: "..\target\release\framediff.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\libmpv-2.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\THIRD_PARTY_NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\GPLv3.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\icon\Icon1.ico"; DestDir: "{app}"; DestName: "FrameDiff.ico"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\FrameDiff"; Filename: "{app}\framediff.exe"; WorkingDir: "{app}"
Name: "{userdesktop}\FrameDiff"; Filename: "{app}\framediff.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\framediff.exe"; WorkingDir: "{app}"; Description: "Launch FrameDiff"; Flags: postinstall nowait skipifsilent

[Code]
const
  PageColor = $1B1818;
  HeaderColor = $151212;
  White = $FFFFFF;
  BodyText = $D8D4D4;
  MutedText = $AAA1A1;
  EditText = $F5F4F4;
  ButtonSecondary = $463F3F;
  ButtonSecondaryHover = $5B5252;
  ButtonSecondaryPressed = $2A2727;
  ButtonPrimaryHover = $E7E4E4;
  ButtonPrimaryPressed = $AAA1A1;

  WM_MOUSEMOVE = $0200;
  WM_LBUTTONDOWN = $0201;
  WM_LBUTTONUP = $0202;
  WM_CAPTURECHANGED = $0215;
  WM_MOUSELEAVE = $02A3;
  WM_NCDESTROY = $0082;
  TME_LEAVE = $0002;

type
  TMouseTrack = record
    Size, Flags: LongWord;
    Window: HWND;
    HoverTime: LongWord;
  end;
  TButtonFace = record
    Face, Text: TNewStaticText;
    Button: TNewButton;
    Primary: Boolean;
  end;

var
  Faces: array [0..3] of TButtonFace;
  FaceCallback: LongWord;
  HoverWindow, PressWindow: HWND;

function CreateRoundRectRgn(Left, Top, Right, Bottom, EllipseWidth, EllipseHeight: Integer): THandle;
  external 'CreateRoundRectRgn@gdi32.dll stdcall';
function SetWindowRgn(Window: HWND; Region: THandle; Redraw: BOOL): Integer;
  external 'SetWindowRgn@user32.dll stdcall';
function DeleteObject(Obj: THandle): BOOL;
  external 'DeleteObject@gdi32.dll stdcall';
function SetWindowTheme(Window: HWND; SubAppName, SubIdList: String): Longint;
  external 'SetWindowTheme@uxtheme.dll stdcall';
function SetWindowSubclass(Window: HWND; Callback, Id, RefData: LongWord): BOOL;
  external 'SetWindowSubclass@comctl32.dll stdcall';
function RemoveWindowSubclass(Window: HWND; Callback, Id: LongWord): BOOL;
  external 'RemoveWindowSubclass@comctl32.dll stdcall';
function DefSubclassProc(Window: HWND; Msg: LongWord; WParam, LParam: Longint): Longint;
  external 'DefSubclassProc@comctl32.dll stdcall';
function TrackMouseEvent(var Track: TMouseTrack): BOOL;
  external 'TrackMouseEvent@user32.dll stdcall';

procedure ApplyProgressColors;
begin
  WizardForm.ProgressGauge.StyleElements := [];
  SetWindowTheme(WizardForm.ProgressGauge.Handle, ' ', ' ');
  SendMessage(WizardForm.ProgressGauge.Handle, $0409, 0, BodyText);
  SendMessage(WizardForm.ProgressGauge.Handle, $2001, 0, ButtonSecondaryPressed);
  WizardForm.ProgressGauge.Invalidate;
end;

procedure RoundControl(Control: TWinControl);
var
  Region: THandle;
begin
  Region := CreateRoundRectRgn(0, 0, Control.Width + 1, Control.Height + 1, 10, 10);
  if Region <> 0 then
    if SetWindowRgn(Control.Handle, Region, True) = 0 then
      DeleteObject(Region);
end;

function FaceHasWindow(Index: Integer; Window: HWND): Boolean;
begin
  Result := False;
  if Window <> 0 then
    Result := (Window = Faces[Index].Face.Handle) or (Window = Faces[Index].Text.Handle);
end;

procedure UpdateFaceColors(Index: Integer);
var
  Fill: TColor;
begin
  if Faces[Index].Primary then begin
    Fill := BodyText;
    if Faces[Index].Button.Enabled then begin
      if FaceHasWindow(Index, PressWindow) and FaceHasWindow(Index, HoverWindow) then
        Fill := ButtonPrimaryPressed
      else if FaceHasWindow(Index, HoverWindow) then
        Fill := ButtonPrimaryHover;
    end;
  end else begin
    Fill := ButtonSecondary;
    if Faces[Index].Button.Enabled then begin
      if FaceHasWindow(Index, PressWindow) and FaceHasWindow(Index, HoverWindow) then
        Fill := ButtonSecondaryPressed
      else if FaceHasWindow(Index, HoverWindow) then
        Fill := ButtonSecondaryHover;
    end;
  end;
  Faces[Index].Face.Color := Fill;
  Faces[Index].Text.Color := Fill;
end;

function FaceMouseProc(Window: HWND; Msg: LongWord; WParam, LParam: Longint;
  Id, Index: LongWord): Longint;
var
  Track: TMouseTrack;
begin
  case Msg of
    WM_MOUSEMOVE:
      if HoverWindow <> Window then begin
        HoverWindow := Window;
        Track.Size := 16;
        Track.Flags := TME_LEAVE;
        Track.Window := Window;
        Track.HoverTime := 0;
        TrackMouseEvent(Track);
        UpdateFaceColors(Index);
      end;
    WM_LBUTTONDOWN:
      begin
        HoverWindow := Window;
        PressWindow := Window;
        UpdateFaceColors(Index);
      end;
    WM_LBUTTONUP, WM_CAPTURECHANGED:
      if PressWindow <> 0 then begin
        PressWindow := 0;
        UpdateFaceColors(Index);
      end;
    WM_MOUSELEAVE:
      if HoverWindow = Window then begin
        HoverWindow := 0;
        UpdateFaceColors(Index);
      end;
    WM_NCDESTROY:
      begin
        if HoverWindow = Window then HoverWindow := 0;
        if PressWindow = Window then PressWindow := 0;
        RemoveWindowSubclass(Window, FaceCallback, Id);
      end;
  end;
  Result := DefSubclassProc(Window, Msg, WParam, LParam);
end;

procedure FaceClick(Sender: TObject);
var
  Index: Integer;
begin
  for Index := 0 to 3 do
    if (Sender = Faces[Index].Face) or (Sender = Faces[Index].Text) then begin
      if Faces[Index].Button.Enabled then
        Faces[Index].Button.OnClick(nil);
      Exit;
    end;
end;

procedure CreateButtonFace(Index: Integer; Button: TNewButton; Primary: Boolean);
var
  Face, FaceText: TNewStaticText;
begin
  { The fix3 label pair sits at the native button bounds, leaving keyboard behavior there. }
  Face := TNewStaticText.Create(WizardForm);
  Face.Parent := Button.Parent;
  Face.SetBounds(Button.Left, Button.Top, Button.Width, Button.Height);
  Face.Anchors := Button.Anchors;
  Face.AutoSize := False;
  Face.WordWrap := False;
  Face.ShowAccelChar := False;
  Face.Caption := '';
  Face.StyleElements := [];
  Face.Cursor := crHand;
  Face.OnClick := @FaceClick;
  RoundControl(Face);

  FaceText := TNewStaticText.Create(WizardForm);
  FaceText.Parent := Face;
  FaceText.AutoSize := False;
  FaceText.SetBounds(ScaleX(4), (Face.Height - ScaleY(16)) div 2,
    Face.Width - ScaleX(8), ScaleY(16));
  FaceText.Alignment := taCenter;
  FaceText.WordWrap := False;
  FaceText.ShowAccelChar := False;
  FaceText.Font.Name := 'Segoe UI';
  FaceText.Font.Size := 9;
  FaceText.Font.Style := [fsBold];
  if Primary then FaceText.Font.Color := PageColor else FaceText.Font.Color := White;
  FaceText.StyleElements := [];
  FaceText.Cursor := crHand;
  FaceText.OnClick := @FaceClick;
  Face.BringToFront;

  Faces[Index].Button := Button;
  Faces[Index].Face := Face;
  Faces[Index].Text := FaceText;
  Faces[Index].Primary := Primary;
  UpdateFaceColors(Index);
  SetWindowSubclass(Face.Handle, FaceCallback, 1, Index);
  SetWindowSubclass(FaceText.Handle, FaceCallback, 1, Index);
end;

function RemoveMnemonicMarkers(const Value: String): String;
var
  I: Integer;
begin
  Result := '';
  for I := 1 to Length(Value) do
    if Value[I] <> '&' then
      Result := Result + Value[I];
end;

procedure UpdateButtonFaces;
var
  Index: Integer;
begin
  HoverWindow := 0;
  PressWindow := 0;
  for Index := 0 to 3 do begin
    Faces[Index].Text.Caption := RemoveMnemonicMarkers(Faces[Index].Button.Caption);
    Faces[Index].Face.Visible := Faces[Index].Button.Visible;
    Faces[Index].Face.Enabled := Faces[Index].Button.Enabled;
    Faces[Index].Text.Enabled := Faces[Index].Button.Enabled;
    UpdateFaceColors(Index);
  end;
end;

procedure StyleText(Item: TNewStaticText; Ink, Background: TColor);
begin
  Item.Font.Name := 'Segoe UI';
  Item.Font.Color := Ink;
  Item.StyleElements := [];
  Item.ParentBackground := False;
  Item.Color := Background;
end;

procedure CreateBrand(Parent: TWinControl);
var
  Brand: TNewStaticText;
begin
  Brand := TNewStaticText.Create(WizardForm);
  Brand.Parent := Parent;
  StyleText(Brand, White, HeaderColor);
  if FontExists('Inter') then
    Brand.Font.Name := 'Inter';
  Brand.Font.Size := 11;
  Brand.WordWrap := False;
  Brand.ShowAccelChar := False;
  Brand.AutoSize := True;
  Brand.Caption := 'FrameDiff';
  Brand.Top := ScaleY(21);
  Brand.Left := Parent.ClientWidth - Brand.Width - ScaleX(30);
  Brand.Anchors := [akTop, akRight];
  Brand.BringToFront;
end;

procedure StyleWelcomePage;
var
  ContentLeft, ContentWidth: Integer;
begin
  ContentLeft := WizardForm.InnerNotebook.Left;
  ContentWidth := WizardForm.InnerNotebook.Width;
  WizardForm.WelcomeLabel1.Caption := 'FrameDiff - Compare images and videos';
  WizardForm.WelcomeLabel1.SetBounds(ContentLeft, ScaleY(80), ContentWidth, ScaleY(28));
  StyleText(WizardForm.WelcomeLabel1, White, PageColor);
  WizardForm.WelcomeLabel1.Font.Name := 'Segoe UI Semibold';
  WizardForm.WelcomeLabel1.Font.Size := 12;
  WizardForm.WelcomeLabel1.Font.Style := [fsBold];

  WizardForm.WelcomeLabel2.Caption :=
    'Compare images and videos side by side with synchronized zoom and playback.' + #13#10#13#10 +
    'Install FrameDiff by clicking Next.';
  WizardForm.WelcomeLabel2.SetBounds(ContentLeft, ScaleY(116), ContentWidth, ScaleY(76));
  StyleText(WizardForm.WelcomeLabel2, BodyText, PageColor);
  WizardForm.WelcomeLabel2.Font.Size := 9;
end;

procedure LayoutContentColumn;
var
  ContentLeft, ContentWidth: Integer;
begin
  ContentLeft := ScaleX(205);
  ContentWidth := WizardForm.InnerPage.ClientWidth - ContentLeft - ScaleX(30);
  WizardForm.InnerNotebook.SetBounds(ContentLeft, WizardForm.InnerNotebook.Top,
    ContentWidth, WizardForm.InnerNotebook.Height);
  WizardForm.StatusLabel.SetBounds(ContentLeft, ScaleY(58), ContentWidth, ScaleY(18));
  WizardForm.FilenameLabel.SetBounds(ContentLeft, ScaleY(80), ContentWidth, ScaleY(18));
  WizardForm.ProgressGauge.SetBounds(ContentLeft, ScaleY(104), ContentWidth, ScaleY(20));
  WizardForm.StatusLabel.Visible := False;
  WizardForm.FilenameLabel.Visible := False;
  WizardForm.ProgressGauge.Visible := False;
  ApplyProgressColors;
end;

procedure StyleCheckList(List: TNewCheckListBox);
begin
  { Keep Inno's row and checkbox drawing. The style only recolors its checked sprites. }
  List.StyleElements := [];
  List.Color := PageColor;
  List.Font.Name := 'Segoe UI';
  List.Font.Color := BodyText;
end;

procedure InitializeWizard;
begin
  WizardForm.Caption := 'Setup - FrameDiff';
  WizardForm.Color := PageColor;
  WizardForm.Font.Name := 'Segoe UI';
  WizardForm.MainPanel.StyleElements := [];
  WizardForm.MainPanel.ParentBackground := False;
  WizardForm.MainPanel.Color := HeaderColor;
  WizardForm.WizardBitmapImage.Visible := False;
  WizardForm.WizardBitmapImage2.Visible := False;
  WizardForm.WizardSmallBitmapImage.Visible := False;

  StyleText(WizardForm.PageNameLabel, White, HeaderColor);
  StyleText(WizardForm.PageDescriptionLabel, BodyText, HeaderColor);
  StyleText(WizardForm.SelectDirLabel, BodyText, PageColor);
  StyleText(WizardForm.SelectDirBrowseLabel, BodyText, PageColor);
  StyleText(WizardForm.DiskSpaceLabel, BodyText, PageColor);
  StyleText(WizardForm.SelectTasksLabel, BodyText, PageColor);
  StyleText(WizardForm.ReadyLabel, BodyText, PageColor);
  StyleText(WizardForm.StatusLabel, BodyText, PageColor);
  StyleText(WizardForm.FilenameLabel, MutedText, PageColor);
  StyleText(WizardForm.PreparingLabel, BodyText, PageColor);
  StyleText(WizardForm.FinishedHeadingLabel, White, PageColor);
  StyleText(WizardForm.FinishedLabel, BodyText, PageColor);
  StyleText(WizardForm.BeveledLabel, MutedText, PageColor);

  WizardForm.SelectDirBitmapImage.Visible := False;
  WizardForm.SelectDirLabel.Width := WizardForm.SelectDirLabel.Width + WizardForm.SelectDirLabel.Left;
  WizardForm.SelectDirLabel.Left := 0;
  WizardForm.DirEdit.StyleElements := [seBorder];
  WizardForm.DirEdit.Color := ButtonSecondaryPressed;
  WizardForm.DirEdit.Font.Color := EditText;
  WizardForm.ReadyMemo.StyleElements := [seBorder];
  WizardForm.ReadyMemo.Color := PageColor;
  WizardForm.ReadyMemo.Font.Color := BodyText;
  StyleCheckList(WizardForm.TasksList);
  StyleCheckList(WizardForm.RunList);

  LayoutContentColumn;
  StyleWelcomePage;
  CreateBrand(WizardForm.WelcomePage);
  CreateBrand(WizardForm.MainPanel);
  CreateBrand(WizardForm.FinishedPage);

  FaceCallback := CreateCallback(@FaceMouseProc);
  CreateButtonFace(0, WizardForm.BackButton, False);
  CreateButtonFace(1, WizardForm.NextButton, True);
  CreateButtonFace(2, WizardForm.CancelButton, False);
  CreateButtonFace(3, WizardForm.DirBrowseButton, False);
  UpdateButtonFaces;
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  UpdateButtonFaces;
  WizardForm.StatusLabel.Visible := CurPageID = wpInstalling;
  WizardForm.FilenameLabel.Visible := CurPageID = wpInstalling;
  WizardForm.ProgressGauge.Visible := CurPageID = wpInstalling;
  if CurPageID = wpWelcome then
    StyleWelcomePage;
  if CurPageID = wpInstalling then
    ApplyProgressColors;
end;
