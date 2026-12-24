# Dibuja el icono (una Z partida de un tajo, como un rayo) y lo mete en el .exe:  icono.ps1 -Exe ruta.exe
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
    foreach ($a in (4, 4, 180), (200, 4, 270), (200, 200, 0), (4, 200, 90)) { $q.AddArc([float]$a[0], [float]$a[1], [float]52, [float]52, [float]$a[2], [float]90) }
    $q.CloseFigure()
    $g.FillPath((New-Object Drawing.Drawing2D.LinearGradientBrush ([Drawing.PointF]::new(0, 0)), ([Drawing.PointF]::new(0, 256)), (Get-Color '#0A1226'), (Get-Color '#26396F')), $q)
    $z = New-Object Drawing.Drawing2D.LinearGradientBrush ([Drawing.PointF]::new(0, 40)), ([Drawing.PointF]::new(0, 216)), (Get-Color '#FFE9B0'), (Get-Color '#FF9A5C')
    foreach ($m in (62, 42, 220, 42, 150, 127, 80, 147, 121, 88, 43, 88), (176, 109, 135, 168, 213, 168, 194, 214, 36, 214, 106, 129)) {
        $g.FillPolygon($z, [Drawing.PointF[]]@(for ($i = 0; $i -lt 12; $i += 2) { [Drawing.PointF]::new($m[$i], $m[$i + 1]) }))
    }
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