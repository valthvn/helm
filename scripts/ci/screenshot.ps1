# Pictures the whole screen: screenshot.ps1 <out.png>
param([Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$screen = [Windows.Forms.Screen]::PrimaryScreen.Bounds
$picture = [Drawing.Bitmap]::new($screen.Width, $screen.Height)
$graphics = [Drawing.Graphics]::FromImage($picture)
$graphics.CopyFromScreen($screen.Location, [Drawing.Point]::Empty, $screen.Size)
$picture.Save([IO.Path]::GetFullPath($Out, $PWD.Path), [Drawing.Imaging.ImageFormat]::Png)
