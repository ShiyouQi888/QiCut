# Run with PowerShell 7. Opens a temporary editor window, captures it and closes it.
[CmdletBinding()]
param(
 [string]$Project,
 [Parameter(Mandatory)][string]$Output,
 [string]$Executable = "$PSScriptRoot\target\debug\qicut-desktop.exe",
 [ValidateRange(960,7680)][int]$Width = 1440,
 [ValidateRange(640,4320)][int]$Height = 900,
 [ValidateRange(0,30)][int]$StartupDelaySeconds = 5,
 [ValidateRange(1,60)][int]$SettleSeconds = 12,
 [ValidateRange(-1,32767)][int]$PreClickClientX = -1,
 [ValidateRange(-1,32767)][int]$PreClickClientY = -1,
 [ValidateRange(-1,32767)][int]$ClickClientX = -1,
 [ValidateRange(-1,32767)][int]$ClickClientY = -1,
 [ValidatePattern('^\d+,\d+$')][string[]]$AdditionalClickClientPoints = @(),
 [ValidateRange(0,5000)][int]$ClickDelayMilliseconds = 180,
 [ValidateRange(0,20)][int]$InspectorWheelSteps = 0,
 [ValidateRange(-1,32767)][int]$WheelClientX = -1,
 [ValidateRange(-1,32767)][int]$WheelClientY = -1,
 [ValidateRange(0,65535)][int]$WindowCommandId = 0,
 [string]$SearchText = ''
)
$ErrorActionPreference = 'Stop'
if (-not [string]::IsNullOrWhiteSpace($Project)) {
 $Project = (Resolve-Path -LiteralPath $Project).Path
}
$Executable = (Resolve-Path -LiteralPath $Executable).Path
$Output = [IO.Path]::GetFullPath($Output)
Add-Type -AssemblyName System.Drawing
if (-not ('QiCutCapture' -as [type])) {
Add-Type @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class QiCutCapture {
 delegate bool Callback(IntPtr w,IntPtr p);
 [DllImport("user32.dll")] static extern bool EnumWindows(Callback c,IntPtr p);
 [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w,out uint p);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr w,StringBuilder s,int n);
 [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr w,int x,int y,int width,int height,bool paint);
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr w,int c);
 [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr w,uint m,IntPtr wp,IntPtr lp);
 [DllImport("user32.dll",CharSet=CharSet.Unicode,EntryPoint="SendMessageW")] static extern IntPtr SendMessageText(IntPtr w,uint m,IntPtr wp,IntPtr lp);
 [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr w,int id);
 [DllImport("user32.dll")] public static extern IntPtr SetFocus(IntPtr w);
 [DllImport("user32.dll")] public static extern bool RedrawWindow(IntPtr w,IntPtr rect,IntPtr region,uint flags);
 [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr w,IntPtr d,uint f);
 public static IntPtr Find(int id) {
  IntPtr result=IntPtr.Zero;
  EnumWindows((w,p)=>{uint process;GetWindowThreadProcessId(w,out process);
   var name=new StringBuilder(256);GetClassName(w,name,256);
   if(process==id && name.ToString()=="QiCutDesktopWindow"){result=w;return false;} return true;
  },IntPtr.Zero);
  return result;
 }
 public static bool SetText(IntPtr w,string value) {
  var text=Marshal.StringToHGlobalUni(value);
  try { return SendMessageText(w,0x000C,IntPtr.Zero,text)!=IntPtr.Zero; }
  finally { Marshal.FreeHGlobal(text); }
 }
}
'@
}
$start = [Diagnostics.ProcessStartInfo]::new($Executable)
$start.UseShellExecute = $false
$start.WindowStyle = [Diagnostics.ProcessWindowStyle]::Hidden
if (-not [string]::IsNullOrWhiteSpace($Project)) {
 $start.ArgumentList.Add($Project)
}
$start.Environment['QICUT_DESKTOP_BACKGROUND'] = '1'
$process = [Diagnostics.Process]::Start($start)
try {
 $deadline = [DateTime]::UtcNow.AddSeconds(30)
 do {
  if ($process.HasExited) { throw "QiCut exited before creating its window." }
  $window = [QiCutCapture]::Find($process.Id)
  if ($window -ne [IntPtr]::Zero) { break }
  Start-Sleep -Milliseconds 100
 } while ([DateTime]::UtcNow -lt $deadline)
 if ($window -eq [IntPtr]::Zero) { throw "QiCut did not create its window." }
 if (-not $process.WaitForInputIdle(30000)) { throw "QiCut did not finish project startup before capture." }
 [void][QiCutCapture]::MoveWindow($window,0,0,$Width,$Height,$true)
 # SW_SHOWNOACTIVATE permits painting without taking keyboard focus.
 [void][QiCutCapture]::ShowWindow($window,4)
 if ($StartupDelaySeconds -gt 0) { Start-Sleep -Seconds $StartupDelaySeconds }
 $sendClientClick = {
  param([int]$X,[int]$Y)
  $clientPoint = ($Y -shl 16) -bor $X
  [void][QiCutCapture]::SendMessage($window,0x0200,[IntPtr]::Zero,[IntPtr]$clientPoint)
  [void][QiCutCapture]::SendMessage($window,0x0201,[IntPtr]1,[IntPtr]$clientPoint)
  [void][QiCutCapture]::SendMessage($window,0x0202,[IntPtr]::Zero,[IntPtr]$clientPoint)
  if ($ClickDelayMilliseconds -gt 0) { Start-Sleep -Milliseconds $ClickDelayMilliseconds }
 }
 if ($PreClickClientX -ge 0 -and $PreClickClientY -ge 0) {
  & $sendClientClick $PreClickClientX $PreClickClientY
 }
 if ($InspectorWheelSteps -gt 0) {
  $wheelX = if ($WheelClientX -ge 0) { $WheelClientX } else { $Width - 30 }
  $wheelY = if ($WheelClientY -ge 0) { $WheelClientY } else { 200 }
  $screenPoint = ($wheelY -shl 16) -bor $wheelX
  $wheel = [IntPtr]((-120 * $InspectorWheelSteps) -shl 16)
  [void][QiCutCapture]::SendMessage($window,0x020A,$wheel,[IntPtr]$screenPoint)
 }
 if ($ClickClientX -ge 0 -and $ClickClientY -ge 0) {
  & $sendClientClick $ClickClientX $ClickClientY
 }
 foreach ($clickPoint in $AdditionalClickClientPoints) {
  $coordinates = $clickPoint.Split(',')
  & $sendClientClick ([int]$coordinates[0]) ([int]$coordinates[1])
 }
 if (-not [string]::IsNullOrWhiteSpace($SearchText)) {
  $searchControl = [QiCutCapture]::GetDlgItem($window,4220)
  if ($searchControl -eq [IntPtr]::Zero) {
   throw "QiCut search field is unavailable."
  }
  [void][QiCutCapture]::SetFocus($searchControl)
  $focusNotification = [IntPtr]((0x0100 -shl 16) -bor 4220)
  [void][QiCutCapture]::SendMessage($window,0x0111,$focusNotification,$searchControl)
  if (-not [QiCutCapture]::SetText($searchControl,$SearchText)) {
   throw "QiCut search field did not accept the requested text."
  }
  # WM_SETTEXT does not emit EN_CHANGE; forward the edit notification just like typing does.
  $searchNotification = [IntPtr]((0x0300 -shl 16) -bor 4220)
  [void][QiCutCapture]::SendMessage($window,0x0111,$searchNotification,$searchControl)
 }
 if ($WindowCommandId -gt 0) {
  [void][QiCutCapture]::SendMessage($window,0x0111,[IntPtr]$WindowCommandId,[IntPtr]::Zero)
 }
 Start-Sleep -Seconds $SettleSeconds
 # Invalidate the workspace and its child controls, then paint synchronously.
 if (-not [QiCutCapture]::RedrawWindow($window,[IntPtr]::Zero,[IntPtr]::Zero,0x185)) {
  throw "QiCut could not redraw before capture."
 }
 $bitmap = [Drawing.Bitmap]::new($Width,$Height,[Drawing.Imaging.PixelFormat]::Format24bppRgb)
 try {
  $graphics = [Drawing.Graphics]::FromImage($bitmap)
  try {
   $dc = $graphics.GetHdc()
   try {
    if (-not [QiCutCapture]::PrintWindow($window,$dc,2)) { throw "Windows capture failed." }
   } finally { $graphics.ReleaseHdc($dc) }
  } finally { $graphics.Dispose() }
  $workspaceContentSamples = 0
  for ($y=60; $y -lt $Height; $y+=17) {
   for ($x=160; $x -lt $Width; $x+=19) {
    $pixel = $bitmap.GetPixel($x,$y)
    if (($pixel.R+$pixel.G+$pixel.B) -gt 60) { $workspaceContentSamples++ }
   }
   if ($workspaceContentSamples -ge 32) { break }
  }
  if ($workspaceContentSamples -lt 32) {
   throw "QiCut workspace did not paint before capture. No screenshot was saved."
  }
  $bitmap.Save($Output,[Drawing.Imaging.ImageFormat]::Png)
 } finally { $bitmap.Dispose() }
 Get-Item -LiteralPath $Output
} finally {
 if (-not $process.HasExited) {
  [void]$process.CloseMainWindow()
  if (-not $process.WaitForExit(3000)) { $process.Kill(); $process.WaitForExit() }
 }
 $process.Dispose()
}
