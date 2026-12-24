# Dibuja recortador.ico (luna y montañas) y lo mete en el .exe:  icono.ps1 -Exe ruta.exe
param([Parameter(Mandatory)][string]$Exe)
Add-Type -AssemblyName System.Drawing
Add-Type -Namespace Rc -Name Res -MemberDefinition @"
[DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)] public static extern IntPtr BeginUpdateResource(string f, bool d);
[DllImport("kernel32.dll", SetLastError=true)] public static extern bool UpdateResource(IntPtr h, IntPtr t, IntPtr n, ushort l, byte[] d, int c);
[DllImport("kernel32.dll", SetLastError=true)] public static extern bool EndUpdateResource(IntPtr h, bool d);
"@
function Get-Color([string]$h) { [Drawing.ColorTranslator]::FromHtml($h) }
function New-Icon([int]$n) {
    $b = New-Object Drawing.Bitmap ($n * 4), ($n * 4); $g = [Drawing.Graphics]::FromImage($b)
    $g.SmoothingMode = 'AntiAlias'; $g.PixelOffsetMode = 'Half'; $g.ScaleTransform($n / 64, $n / 64)
    $q = New-Object Drawing.Drawing2D.GraphicsPath
    foreach ($a in (4, 4, 180), (208, 4, 270), (208, 208, 0), (4, 208, 90)) { $q.AddArc([float]$a[0], [float]$a[1], [float]44, [float]44, [float]$a[2], [float]90) }
    $q.CloseFigure()
    $g.FillPath((New-Object Drawing.Drawing2D.LinearGradientBrush ([Drawing.PointF]::new(0, 0)), ([Drawing.PointF]::new(0, 256)), (Get-Color '#0A1226'), (Get-Color '#26396F')), $q)
    $g.SetClip($q)
    $g.FillEllipse((New-Object Drawing.SolidBrush (Get-Color '#F1EDE0')), 138, 36, 74, 74)
    $g.FillPolygon((New-Object Drawing.SolidBrush (Get-Color '#8FA2D0')), [Drawing.PointF[]]@([Drawing.PointF]::new(-10, 260), [Drawing.PointF]::new(92, 98), [Drawing.PointF]::new(196, 260)))
    $g.FillPolygon((New-Object Drawing.SolidBrush (Get-Color '#CFD8EC')), [Drawing.PointF[]]@([Drawing.PointF]::new(84, 260), [Drawing.PointF]::new(176, 134), [Drawing.PointF]::new(270, 260)))
    $g.Dispose()
    $o = New-Object Drawing.Bitmap $n, $n; $g = [Drawing.Graphics]::FromImage($o)
    $g.InterpolationMode = 'HighQualityBicubic'; $g.PixelOffsetMode = 'Half'; $g.DrawImage($b, 0, 0, $n, $n); $g.Dispose(); $b.Dispose()
    $m = New-Object IO.MemoryStream; $o.Save($m, [Drawing.Imaging.ImageFormat]::Png); , $m.ToArray()
}
$sizes = 16, 24, 32, 48, 256
$h = [Rc.Res]::BeginUpdateResource($Exe, $false)
if ($h -eq [IntPtr]::Zero) { throw 'No pude abrir el .exe' }
$out = New-Object IO.MemoryStream; $w = New-Object IO.BinaryWriter $out
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count)
for ($k = 0; $k -lt $sizes.Count; $k++) {
    $d = New-Icon $sizes[$k]
    $null = [Rc.Res]::UpdateResource($h, [IntPtr]3, [IntPtr]($k + 1), 0, $d, $d.Length)
    $n = [byte]($sizes[$k] % 256)
    $w.Write($n); $w.Write($n); $w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]$d.Length); $w.Write([uint16]($k + 1))
}
$d = $out.ToArray()
$null = [Rc.Res]::UpdateResource($h, [IntPtr]14, [IntPtr]1, 0, $d, $d.Length)
if (-not [Rc.Res]::EndUpdateResource($h, $false)) { throw 'No pude guardar el icono' }