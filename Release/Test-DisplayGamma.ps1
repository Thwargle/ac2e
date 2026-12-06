[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$DevelopmentCapture,
    [Parameter(Mandatory)][string]$ShippingCapture,
    [ValidateRange(1,30)][int]$SwatchRow = 16
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
# Run each client with -AC2ControllerSmoke -AC2GammaCalibration at default display gamma.
# The shader draws 32-pixel swatches before the HUD. Choose an uncovered row when
# a small viewport places part of the chat window over the strip.
$levels = @(0, .003, .018, .05, .18, .5, .75, 1)
function Read-Swatches([string]$Capture) {
    $image = [System.Drawing.Bitmap]::new((Resolve-Path -LiteralPath $Capture).Path)
    try {
        $x = [int][Math]::Floor($image.Width / 2)
        $y = [int][Math]::Floor(2 * $image.Height / 3) + $SwatchRow
        for ($i = 0; $i -lt $levels.Length; $i++) {
            $pixel = $image.GetPixel(($x + 32 * $i + 16), $y)
            $expected = [int][Math]::Round(255 * [Math]::Pow($levels[$i], 1 / 2.2))
            foreach ($channel in @($pixel.R, $pixel.G, $pixel.B)) {
                if ([Math]::Abs($expected - $channel) -gt 1) {
                    throw "Gamma calibration failed in $Capture at linear level $($levels[$i]). Expected $expected, sampled $channel."
                }
                [int]$channel
            }
        }
    } finally {
        $image.Dispose()
    }
}
$reference = @(Read-Swatches $DevelopmentCapture)
$shipping = @(Read-Swatches $ShippingCapture)
for ($i = 0; $i -lt $reference.Length; $i++) {
    if ([Math]::Abs($reference[$i] - $shipping[$i]) -gt 1) {
        throw "Development and Shipping differ at channel sample $i ($($reference[$i]) versus $($shipping[$i]))."
    }
}
Write-Output "All 8 linear swatches matched the display curve and development reference within one 8-bit step per channel."
