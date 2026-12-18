param(
    [ValidateSet('Pair','Runner','Gatherer','Back','WaveRunner','WaveGatherer','Studio')][string]$View = 'Pair',
    [ValidateRange(1.5, 30.0)][double]$Distance = 2.24,
    [ValidatePattern('^[a-zA-Z0-9_-]+\.png$')][string]$Shot,
    [switch]$BuildOnly,
    [switch]$Rebuild
)
# Link the unmodified Facet demo against its existing release libraries.
# Its asset location is compiled in. Give this private build an art-local root.
$ErrorActionPreference = 'Stop'
$art = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$repo = Split-Path $art
$release = Join-Path $repo 'target/release'
$cache = Join-Path $art '.tools/jungle-player'
$exe = Join-Path $cache 'Facet-Players.exe'
$stage = Join-Path $cache 'assets/models'
$manifest = Join-Path $cache 'crates/demo'
New-Item -ItemType Directory -Force -Path $stage,$manifest | Out-Null
$main = Join-Path $repo 'crates/demo/src/main.rs'
if ($Rebuild -or !(Test-Path $exe) -or (Get-Item $main).LastWriteTimeUtc -gt (Get-Item $exe).LastWriteTimeUtc) {
    # Bevy derives read the original manifest alongside the compiled-in path.
    Copy-Item -LiteralPath "$repo/crates/demo/Cargo.toml" -Destination $manifest
    $deps = Join-Path $release 'deps'
    $flags = Get-ChildItem "$release/build/demo-*/out/flags.rs" | Sort-Object LastWriteTimeUtc -Descending | Select-Object -First 1
    if (!$flags) { throw 'The repository needs an existing Facet release build of demo with its dependency libraries.' }
    $options = @('--edition=2024','--crate-name','facet_players','-C','opt-level=1','-C','debuginfo=0','-L',"dependency=$deps")
    foreach ($lib in @('bevy','facet','serde_json')) {
        $file = Get-ChildItem "$deps/lib$lib-*.rlib" | Sort-Object LastWriteTimeUtc -Descending | Select-Object -First 1
        if (!$file) { throw "Missing release library for $lib" }
        $options += @('--extern', "$lib=$($file.FullName)")
    }
    $native = Get-ChildItem "$release/build/*/output" | Select-String '^cargo::?rustc-link-search=native=(.*)$' |
        ForEach-Object { $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
    foreach ($dir in $native) { $options += @('-L',"native=$dir") }
    $previous = $env:CARGO_MANIFEST_DIR, $env:OUT_DIR
    try {
        $env:CARGO_MANIFEST_DIR = $manifest
        $env:OUT_DIR = $flags.DirectoryName
        & rustc @options $main -o $exe
        if ($LASTEXITCODE) { throw 'Failed to link the Facet demo against the local release libraries.' }
    } finally {
        $env:CARGO_MANIFEST_DIR, $env:OUT_DIR = $previous
    }
}
if ($BuildOnly) { return }
foreach ($name in @('coral-runner','canopy-gatherer')) {
    Copy-Item -LiteralPath "$art/subjects/$name/model/$name.glb" -Destination "$stage/$name.glb" -Force
}
$models = switch ($View) {
    { $_ -in 'Runner','WaveRunner' } { 'coral-runner' }
    { $_ -in 'Gatherer','WaveGatherer' } { 'canopy-gatherer' }
    default { 'coral-runner,canopy-gatherer' }
}
# Keep the models on the same patch of grass as the camera moves away.
$culture = [Globalization.CultureInfo]::InvariantCulture
$pitch = -[Math]::Atan(0.676 / $Distance)
$launch = @('--model',$models,'--dist',$Distance.ToString($culture),'--pitch',$pitch.ToString($culture),'--calm','--empty','--kit','--slot','3')
if ($View -ne 'Studio') { $launch += @('--plant-gallery','--z',($Distance - 8.24).ToString($culture)) }
if ($View -eq 'Back') { $launch += @('--face','3.141593') }
elseif ($View -eq 'Pair') { $launch += @('--face','0.21') }
if ($View.StartsWith('Wave')) { $launch += '--wave' }
if ($Shot) {
    $target = Join-Path $PSScriptRoot $Shot
    if (Test-Path -LiteralPath $target) { throw 'That capture already exists. Choose a new version.' }
    $launch += @('--shot', $target, '--shot-delay','2.5','--fixed','60')
}
& $exe @launch
if ($LASTEXITCODE) { throw "The preview exited with code $LASTEXITCODE" }
if ($Shot -and !(Test-Path -LiteralPath $target)) { throw 'The game did not save its screenshot.' }
