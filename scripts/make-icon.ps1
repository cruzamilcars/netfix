# Genera app-icon.png (512x512) para NetFix usando solo System.Drawing.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

$w = 512
$h = 512
$bmp = New-Object System.Drawing.Bitmap($w, $h)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
$g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAlias

# Fondo: degradado azul noche (dark mode)
$rect = New-Object System.Drawing.Rectangle(0, 0, $w, $h)
$brush = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
    $rect,
    [System.Drawing.Color]::FromArgb(15, 23, 42),
    [System.Drawing.Color]::FromArgb(2, 6, 23),
    45
)
$g.FillEllipse($brush, -80, -80, 672, 672)

# Líneas que conectan los nodos (malla de red)
$cyan = [System.Drawing.Color]::FromArgb(34, 211, 238)
$pen = New-Object System.Drawing.Pen($cyan, 16)
$pen.StartCap = [System.Drawing.Drawing2D.LineCap]::Round
$pen.EndCap = [System.Drawing.Drawing2D.LineCap]::Round

$A = New-Object System.Drawing.Point(256, 186)
$B = New-Object System.Drawing.Point(140, 330)
$C = New-Object System.Drawing.Point(372, 330)

$g.DrawLine($pen, $B, $A)
$g.DrawLine($pen, $A, $C)
$g.DrawLine($pen, $B, $C)

# Nodos de la malla
$dot = New-Object System.Drawing.SolidBrush($cyan)
$g.FillEllipse($dot, 228, 158, 56, 56)
$g.FillEllipse($dot, 112, 302, 56, 56)
$g.FillEllipse($dot, 344, 302, 56, 56)

# Nodo central (conexión restablecida)
$emerald = [System.Drawing.Color]::FromArgb(52, 211, 153)
$dot2 = New-Object System.Drawing.SolidBrush($emerald)
$g.FillEllipse($dot2, 244, 314, 24, 24)

$root = Split-Path -Parent $PSScriptRoot
$out = Join-Path $root 'app-icon.png'
$bmp.Save($out, [System.Drawing.Imaging.ImageFormat]::Png)

$g.Dispose()
$bmp.Dispose()
Write-Output "Icono generado: $out"