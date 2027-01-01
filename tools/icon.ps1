# Write the native multi-resolution icon from the same three bars as the toolbar.
Add-Type -AssemblyName System.Drawing
$icons = foreach ($px in 16,24,32,48,64,128,256) {
    $bmp = [Drawing.Bitmap]::new($px,$px)
    $canvas = [Drawing.Graphics]::FromImage($bmp)
    $canvas.ScaleTransform($px/64,$px/64)
    $canvas.SmoothingMode = 'AntiAlias'
    $shape = [Drawing.Drawing2D.GraphicsPath]::new()
    foreach ($a in @(@(1,1,180),@(39,1,270),@(39,39,0),@(1,39,90))) {
        $shape.AddArc($a[0],$a[1],24,24,$a[2],90)
    }
    $shape.CloseFigure()
    $ink = [Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml('#142630'))
    $mint = [Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml('#66e1cc'))
    $canvas.FillPath($ink,$shape)
    $canvas.FillRectangle($mint,14,22,8,20)
    $canvas.FillRectangle($mint,28,11,8,42)
    $canvas.FillRectangle($mint,42,18,8,28)
    $ms = [IO.MemoryStream]::new()
    $bmp.Save($ms,[Drawing.Imaging.ImageFormat]::Png)
    [pscustomobject]@{Px=$px;Data=$ms.ToArray()}
    foreach ($o in @($ink,$mint,$shape,$canvas,$bmp,$ms)) { $o.Dispose() }
}
$writer = [IO.BinaryWriter]::new([IO.File]::Create((Join-Path $PSScriptRoot '..\skimflare.ico')))
try {
    $writer.Write([uint16]0)
    $writer.Write([uint16]1)
    $writer.Write([uint16]$icons.Count)
    $offset = 6+16*$icons.Count
    foreach ($icon in $icons) {
        $writer.Write([byte]($icon.Px%256))
        $writer.Write([byte]($icon.Px%256))
        $writer.Write([uint16]0)
        $writer.Write([uint16]1)
        $writer.Write([uint16]32)
        $writer.Write([int]$icon.Data.Length)
        $writer.Write([int]$offset)
        $offset += $icon.Data.Length
    }
    foreach ($icon in $icons) { $writer.Write([byte[]]$icon.Data) }
} finally { $writer.Dispose() }
