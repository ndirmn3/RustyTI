# Draws the RustyTI icon (assets/rustyti.png and a multi-size assets/rustyti.ico).
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
$assets = Join-Path $PSScriptRoot "..\assets"

function Draw([int]$size) {
    $bmp = New-Object System.Drawing.Bitmap $size, $size
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = "AntiAlias"
    $s = $size / 256.0   # same grid as logo-concepts\a-flat.svg
    $red = [System.Drawing.Color]::FromArgb(255, 196, 43, 28)
    $redFill = New-Object System.Drawing.SolidBrush $red
    $white = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::White)
    function RoundRect($x, $y, $w, $h, $r) {
        $p = New-Object System.Drawing.Drawing2D.GraphicsPath
        $x *= $s; $y *= $s; $w *= $s; $h *= $s; $d = 2 * $r * $s
        $p.AddArc($x, $y, $d, $d, 180, 90); $p.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
        $p.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90); $p.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
        $p.CloseFigure(); $p
    }
    $g.FillPath($redFill, (RoundRect 48 8 160 240 36))
    $g.FillPath($white, (RoundRect 72 32 112 80 14))
    # A heavier graph line keeps it visible in the 16 and 32 px icons.
    $width = if ($size -le 32) { 20 } else { 14 }
    $line = New-Object System.Drawing.Pen $red, ($width * $s)
    $line.StartCap = "Round"; $line.EndCap = "Round"; $line.LineJoin = "Round"
    $g.DrawLines($line, [System.Drawing.PointF[]]@(
        (New-Object System.Drawing.PointF (88 * $s), (92 * $s)), (New-Object System.Drawing.PointF (116 * $s), (68 * $s)),
        (New-Object System.Drawing.PointF (138 * $s), (80 * $s)), (New-Object System.Drawing.PointF (168 * $s), (52 * $s))))
    foreach ($y in 136, 188) { foreach ($x in 72, 136) { $g.FillPath($white, (RoundRect $x $y 48 36 12)) } }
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
