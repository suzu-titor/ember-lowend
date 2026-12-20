# Windows-only, offline staging for a reviewed opaque scenery albedo.
param(
    [Parameter(Mandatory)][string]$Source,
    [Parameter(Mandatory)][string]$Out,
    [Parameter(Mandatory)][switch]$OpaqueSrgbScenery
)
$ErrorActionPreference = 'Stop'
if (!$OpaqueSrgbScenery) { throw 'Review the material first' }
$inputPath = (Get-Item -LiteralPath $Source).FullName
$root = [IO.Path]::GetFullPath($Out)
if (Test-Path -LiteralPath $root) { throw 'Use a new private staging directory' }
$parent = Get-Item -LiteralPath (Split-Path $root -Parent)
for ($p = $parent; $p; $p = $p.Parent) {
    if ($p.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Redirected output path' }
}
$ember = (Get-Item -LiteralPath "$PSScriptRoot/../target/release/ember.exe").FullName
$leaf = Split-Path $inputPath -Leaf
if ($leaf -notmatch '\.(png|jpe?g)$') { throw 'Unsupported filename' }
if (!('EmberTexture' -as [type])) {
Add-Type -ReferencedAssemblies System.Drawing,System.Web.Extensions -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Text;
using System.Web.Script.Serialization;

public static class EmberTexture {
    public static void Decode(string file, string ppm) {
        using (var b = new Bitmap(file)) {
            var fmt = b.RawFormat.Guid;
            if ((fmt != ImageFormat.Png.Guid && fmt != ImageFormat.Jpeg.Guid) ||
                b.Width > 2048 || b.Height > 2048 || b.Width < 2 || b.Height < 2 ||
                (b.Width & (b.Width-1)) != 0 || (b.Height & (b.Height-1)) != 0)
                throw new InvalidDataException("Expected power-of-two PNG or JPEG, 2-2048");
            foreach (var id in b.PropertyIdList)
                if (id == 0x8773 || id == 0x112)
                    throw new InvalidDataException("Embedded profile or orientation requires review");
            using (var stream = new BufferedStream(File.Open(ppm, FileMode.CreateNew))) {
                var header = Encoding.ASCII.GetBytes("P6\n"+b.Width+" "+b.Height+"\n255\n");
                stream.Write(header, 0, header.Length);
                for (int y=0; y<b.Height; ++y)
                    for (int x=0; x<b.Width; ++x) {
                        var c = b.GetPixel(x,y);
                        if (c.A != 255) throw new InvalidDataException("Nonopaque pixel");
                        stream.WriteByte(c.R); stream.WriteByte(c.G); stream.WriteByte(c.B);
                    }
            }
        }
    }
    public static void Encode(string pack, string output, bool jpeg) {
        var reader = new JavaScriptSerializer { MaxJsonLength = 20000000 };
        var data = reader.Deserialize<object[]>(File.ReadAllText(pack));
        var level = (object[])((object[])data[1])[0];
        int w=(int)level[0], h=(int)level[1], i=0;
        var rgb=(object[])level[2];
        using (var b = new Bitmap(w,h,PixelFormat.Format24bppRgb)) {
            for (int y=0; y<h; ++y)
                for (int x=0; x<w; ++x)
                    b.SetPixel(x,y,Color.FromArgb((int)rgb[i++],(int)rgb[i++],(int)rgb[i++]));
            using (var stream=File.Open(output,FileMode.CreateNew))
                b.Save(stream, jpeg ? ImageFormat.Jpeg : ImageFormat.Png);
        }
    }
}
'@
}
$null = New-Item -ItemType Directory -Path $root
[EmberTexture]::Decode($inputPath,"$root/source.ppm")
& $ember texture "$root/source.ppm" "$root/pack.json" --opaque-srgb-scenery
if ($LASTEXITCODE) { throw 'Ember rejected texture' }
[EmberTexture]::Encode("$root/pack.json","$root/$leaf",($leaf -match '\.jpe?g$'))
