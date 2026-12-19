# Run from a source checkout, after cargo test and npm test.
param([Parameter(Mandatory=$true)][string]$NodeLicense,[switch]$Offline)
$ErrorActionPreference='Stop'
$NodeLicense=(Resolve-Path -LiteralPath $NodeLicense).Path
Push-Location -LiteralPath $PSScriptRoot
try {
    $env:CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$PSScriptRoot=."
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'Rust build failed' }
    $node=(Get-Command node.exe).Source
    if ((& $node -p 'process.arch') -ne 'x64') { throw 'Use Windows x64 Node' }
    $version=(Get-Content package.json -Raw | ConvertFrom-Json).version
    $name="AD22-Trace-v$version-win-x64"
    $dst=Join-Path $PSScriptRoot "dist\build-$([guid]::NewGuid())\$name"
    $zip=Join-Path $PSScriptRoot "dist\$name.zip"
    if (Test-Path -LiteralPath $zip) { throw 'ZIP exists. Move it before building another.' }
    foreach($folder in @('src','bridge','runtime','runtime\licenses','examples','.agents\skills\ad22-drawio\agents','tests')) {
        New-Item -ItemType Directory -Path (Join-Path $dst $folder) -Force | Out-Null
    }
    $files=@('README.md','Setup.cmd','Setup.ps1','Connect-AD22.ps1','Reader.cmd','Demo.cmd',
        'package.json','package-lock.json','bridge\TracePanel.pas.in','bridge\TracePanel.dfm','bridge\Trace.PrjScr',
        '.agents\skills\ad22-drawio\SKILL.md','.agents\skills\ad22-drawio\agents\openai.yaml',
        'examples\Aurora.drawio','examples\project.json','examples\diagram.json','examples\build.js',
        'src\main.js','src\diagnose.js','src\setup.js','src\desktop.js','src\model.js','src\drawio.js','src\bridge.js','src\service.js',
        'tests\desktop.test.js','tests\core.test.js','tests\mcp.test.js','tests\wake.test.js')
    foreach ($p in $files) { Copy-Item -LiteralPath $p -Destination (Join-Path $dst $p) }
    Copy-Item -LiteralPath 'target\release\Trace.exe','target\release\TraceWake.exe','target\release\TraceCheck.exe' -Destination $dst
    Copy-Item -LiteralPath $node -Destination "$dst\runtime\node.exe"
    Copy-Item -LiteralPath $NodeLicense -Destination "$dst\runtime\NODE-LICENSE.txt"
    $meta=cargo metadata --locked --format-version 1 --filter-platform x86_64-pc-windows-gnu | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw 'Cargo metadata failed' }
    foreach($pkg in $meta.packages){
        if (!$pkg.source) { continue }
        $dir=Split-Path -Parent $pkg.manifest_path
        foreach($license in (Get-ChildItem -LiteralPath $dir -File -Filter 'license*')){
            Copy-Item -LiteralPath $license.FullName -Destination "$dst\runtime\licenses\$($pkg.name)-$($pkg.version)-$($license.Name).txt"
        }
    }
    Push-Location -LiteralPath $dst
    try {
        $opts=@('ci','--ignore-scripts','--omit=dev','--no-audit','--no-fund')
        if($Offline){$opts+='--offline'}
        npm.cmd @opts
        if ($LASTEXITCODE -ne 0) { throw 'npm ci failed' }
    } finally { Pop-Location }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [IO.Compression.ZipFile]::CreateFromDirectory($dst,$zip,[IO.Compression.CompressionLevel]::Optimal,$true)
    $hash=(Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant()
    [IO.File]::WriteAllText("$zip.sha256","$hash  $name.zip",[Text.Encoding]::ASCII)
    Write-Host "$zip  $hash"
} finally { Pop-Location }
