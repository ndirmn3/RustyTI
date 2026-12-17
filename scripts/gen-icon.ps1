# Draws the RustyTI icon (assets/rustyti.png and a multi-size assets/rustyti.ico).
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
$assets = Join-Path $PSScriptRoot "..\assets"

function Draw([int]$size) {
    $bmp = New-Object System.Drawing.Bitmap $size, $size
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = "AntiAlias"
    $s = $size / 64.0
    function RoundRect($x, $y, $w, $h, $r) {
        $p = New-Object System.Drawing.Drawing2D.GraphicsPath
        $p.AddArc($x, $y, 2 * $r, 2 * $r, 180, 90); $p.AddArc($x + $w - 2 * $r, $y, 2 * $r, 2 * $r, 270, 90)
        $p.AddArc($x + $w - 2 * $r, $y + $h - 2 * $r, 2 * $r, 2 * $r, 0, 90); $p.AddArc($x, $y + $h - 2 * $r, 2 * $r, 2 * $r, 90, 90)
        $p.CloseFigure(); $p
    }
    $body = RoundRect (10 * $s) (2 * $s) (44 * $s) (60 * $s) (9 * $s)
    $g.FillPath((New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 196, 43, 28))), $body)
    $screen = RoundRect (16 * $s) (8 * $s) (32 * $s) (20 * $s) (3 * $s)
    $g.FillPath((New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 246, 240, 232))), $screen)
    $line = New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(255, 196, 43, 28)), (2.4 * $s)
    $g.DrawLines($line, [System.Drawing.PointF[]]@(
        (New-Object System.Drawing.PointF (19 * $s), (23 * $s)), (New-Object System.Drawing.PointF (26 * $s), (16 * $s)),
        (New-Object System.Drawing.PointF (33 * $s), (20 * $s)), (New-Object System.Drawing.PointF (45 * $s), (11 * $s))))
    $key = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 255, 255, 255))
    foreach ($row in 0..2) { foreach ($col in 0..2) {
        $k = RoundRect ((16 + $col * 11.5) * $s) ((34 + $row * 8.5) * $s) (9 * $s) (5.5 * $s) (2 * $s)
        $g.FillPath($key, $k)
    } }
    $g.Dispose()
    $bmp
}

$entries = @()
foreach ($size in 256, 48, 32, 16) {
    $bmp = Draw $size
    $ms = New-Object System.IO.MemoryStream
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    if ($size -eq 256) { [IO.File]::WriteAllBytes((Join-Path $assets "rustyti.png"), $ms.ToArray()) }
    $entries += , @($size, $ms.ToArray())
}
$out = New-Object System.IO.MemoryStream
$w = New-Object System.IO.BinaryWriter $out
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$entries.Count)
$offset = 6 + 16 * $entries.Count
foreach ($e in $entries) {
    $dim = if ($e[0] -ge 256) { 0 } else { $e[0] }
    $w.Write([byte]$dim); $w.Write([byte]$dim); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]$e[1].Length); $w.Write([uint32]$offset)
    $offset += $e[1].Length
}
foreach ($e in $entries) { $w.Write($e[1]) }
[IO.File]::WriteAllBytes((Join-Path $assets "rustyti.ico"), $out.ToArray())
"icon written"
