$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item index.html dist/ -Force
Copy-Item ui dist/ -Recurse -Force
Copy-Item images dist/ -Recurse -Force
Add-Type -AssemblyName System.Drawing
New-Item -ItemType Directory -Force src-tauri/icons | Out-Null
$source = [Drawing.Bitmap]::new((Resolve-Path images/eye.jpg).Path)
$stream = [IO.File]::Create((Join-Path $PSScriptRoot 'src-tauri/icons/icon.ico'))
$writer = [IO.BinaryWriter]::new($stream)
$sizes = @(16,32,48,64,128,256)
$writer.Write([uint16]0); $writer.Write([uint16]1); $writer.Write([uint16]$sizes.Length)
$offset = 6 + 16*$sizes.Length
$payload = [Collections.Generic.List[byte[]]]::new()
foreach ($n in $sizes) {
  $bmp = [Drawing.Bitmap]::new($n,$n)
  $g = [Drawing.Graphics]::FromImage($bmp)
  $g.InterpolationMode = [Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
  $g.DrawImage($source,[Drawing.Rectangle]::new(0,0,$n,$n),[int]($source.Width*.08),[int]($source.Height*.08),[int]($source.Width*.84),[int]($source.Height*.84),[Drawing.GraphicsUnit]::Pixel)
  $g.Dispose()
  # Flatten tone bands while retaining the original hand-drawn lines.
  for($y=0;$y -lt $n;$y++){for($x=0;$x -lt $n;$x++){
    $c=$bmp.GetPixel($x,$y); $r=[int]([Math]::Round($c.R/17)*17); $v=[int]([Math]::Round($c.G/17)*17); $b=[int]([Math]::Round($c.B/17)*17)
    $bmp.SetPixel($x,$y,[Drawing.Color]::FromArgb(255,$r,$v,$b))
  }}
  $ms=[IO.MemoryStream]::new(); $bmp.Save($ms,[Drawing.Imaging.ImageFormat]::Png); $data=$ms.ToArray(); $payload.Add($data)
  $writer.Write([byte]($n%256)); $writer.Write([byte]($n%256)); $writer.Write([uint16]0); $writer.Write([uint16]1); $writer.Write([uint16]32); $writer.Write([uint32]$data.Length); $writer.Write([uint32]$offset)
  $offset += $data.Length; $ms.Dispose(); $bmp.Dispose()
}
foreach ($data in $payload){$writer.Write([byte[]]$data)}
$writer.Dispose(); $source.Dispose()
