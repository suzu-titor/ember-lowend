# Windows-only lab runner for a trusted portable x64 STK 1.5 development copy.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Game,
    [Parameter(Mandatory)][string]$Out,
    [ValidateSet('Stock','Low','ReducedAF','Asset')][string]$Profile = 'Low',
    [ValidateSet('1920x1080','1280x720','960x540','854x480','640x360')][string]$Size = '1280x720',
    [string]$PresentMon,
    [switch]$PowerSaving,
    [switch]$Memory,
    [switch]$IntelVulkan,
    [switch]$Run,
    [ValidateRange(60,600)][int]$TimeoutSeconds = 240
)
$ErrorActionPreference = 'Stop'
$gamePath = (Get-Item -LiteralPath $Game).FullName
$directory = Split-Path $gamePath -Parent
$gameHash = (Get-FileHash -LiteralPath $gamePath).Hash
if ($gameHash -ne 'CBBC2E03A79C669C02878A7345E46094657A7A8C4F4FD97496F909A0BCD5A650') {
    throw 'Expected the portable STK 1.5 x86_64 release'
}
$mesh = Join-Path $directory '../../data/tracks/black_forest/grass_and_flowers_1.spm'
$meshHash = (Get-FileHash -LiteralPath $mesh).Hash
$expectedMesh = if ($Profile -eq 'Asset') {
    '64DD1A569611E64457454E9836B0A33445D5BCC455BAD429A4B4F03DDD45320B'
} else {
    '597C2F37BD73580E14E38A0FE112247854ECA10E9220E23F623EDAD1A2CE9358'
}
if ($meshHash -ne $expectedMesh) { throw 'Unexpected scenery for this profile' }
$replay = Join-Path $directory '../../data/replay/benchmark_black_forest.replay'
if (!(Test-Path -LiteralPath $replay)) { $replay = Join-Path $directory 'data/replay/benchmark_black_forest.replay' }
$replayHash = (Get-FileHash -LiteralPath $replay).Hash
if ($replayHash -ne '0049A18428049C02DCFDB6E2944C7BA7196F2A0017F239D0305ED12FB15614DF') {
    throw 'Unexpected Black Forest replay'
}
$ember = (Get-Item -LiteralPath "$PSScriptRoot/../target/release/ember.exe").FullName
$root = [IO.Path]::GetFullPath($Out)
if (Test-Path -LiteralPath $root) { throw 'Use a fresh private output directory' }
$parent = Get-Item -LiteralPath (Split-Path $root -Parent)
for ($p = $parent; $p; $p = $p.Parent) {
    if ($p.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Redirected output path' }
}
if ($root -match '[^ -~]' -or $root.StartsWith('\')) { throw 'Use a local ASCII path for STK_SAVEDIR' }
if ($PresentMon) {
    $PresentMon = (Get-Item -LiteralPath $PresentMon).FullName
    if ((Get-FileHash -LiteralPath $PresentMon).Hash -ne '809c339627136cb618b1c702a330045614d90bed42a9a4c74f0d817d8142845a') {
        throw 'Expected official PresentMon console 2.6.1 x64'
    }
}
$width,$height = $Size.Split('x')
$flags = "--benchmark --windowed --screensize=$Size"
$video = 'enable_dynamic_lights="true" enable_bloom="false" enable_glow="false" enable_light_shaft="false" hq_mipmap="false" ssr="false"'
$gfx = 'animated-characters="true" mlaa="false" ssao="false" light_scatter="false" Degraded_IBL="true" pcss="false"'
if ($Profile -ne 'Stock') {
    $video = 'enable_dynamic_lights="false" enable_bloom="false" enable_glow="false" enable_light_shaft="false" enable_high_definition_textures="2" hq_mipmap="false" ssr="false"'
    $gfx = 'particles-effecs="1" animated-characters="false" geometry-level="0" anisotropic="4" mlaa="false" ssao="false" light_scatter="false" shadows_resolution="0" Degraded_IBL="true" pcss="false"'
}
if ($Profile -eq 'ReducedAF') { $flags += ' --anisotropic=0' }
$xml = @"
<stkconfig version="8">
  <enable_internet value="2"/>
  <camera-present value="1"/>
  <Video render_driver="opengl" fullscreen="false" prev_fullscreen="false" remember_window_location="false" show_fps="false" show_story_mode_timer="true" show_speedrun_timer="false" force_legacy_device="false" split_screen_horizontally="true" enable_texture_compression="true" enable_dof="false" old_driver_popup="true" vulkan_fullscreen_desktop="true" non_ge_fullscreen_desktop="false" $video/>
  <GFX swap-interval-vsync="0" motionblur_enabled="false" $gfx/>
</stkconfig>
"@
$pref = 'GpuPreference=1;'
if ($IntelVulkan) {
    $xml = $xml.Replace('render_driver="opengl"','render_driver="vulkan"')
    $flags = $flags.Replace('--anisotropic=0','--anisotropic=2')
}
$plan = [ordered]@{
    version=1; profile=$Profile; arguments=$flags; timeout=$TimeoutSeconds
    game_sha256=$gameHash; mesh_sha256=$meshHash
    collector=[bool]$PresentMon; settings=$xml; power_saving=[bool]$PowerSaving
    replay_sha256=$replayHash; memory=[bool]$Memory
    recovery='Only a fresh save directory is used. Keep outputs private. Remove only an unchanged temporary GPU preference.'
}
if (!$Run) { $plan | ConvertTo-Json; return }
if ($parent.PSDrive.Free -lt 1GB) { throw 'Reserve at least 1 GiB for each trial' }
$null = New-Item -ItemType Directory -Path $root
function Write-Record($Name, $Data) {
    $dest = Join-Path $root $Name
    [IO.File]::WriteAllText("$dest.tmp", ($Data | ConvertTo-Json -Depth 8))
    [IO.File]::Move("$dest.tmp",$dest)
}
function Start-Isolated($Arguments,$Folder) {
    $info = New-Object Diagnostics.ProcessStartInfo
    $info.FileName = $gamePath
    $info.WorkingDirectory = Split-Path $gamePath -Parent
    $info.UseShellExecute = $false
    $info.Arguments = $Arguments
    if ($IntelVulkan) { $info.EnvironmentVariables['VK_LOADER_DRIVERS_SELECT']='igvk64.json' }
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    foreach ($key in @($info.EnvironmentVariables.Keys)) {
        if ($key -like 'SUPERTUXKART_*') { $info.EnvironmentVariables.Remove($key) }
    }
    $info.EnvironmentVariables['SUPERTUXKART_SAVEDIR'] = $Folder.Replace('\','/')
    $info.EnvironmentVariables['APPDATA'] = $Folder
    $info.EnvironmentVariables['LOCALAPPDATA'] = $Folder
    $process = [Diagnostics.Process]::Start($info)
    $process.BeginOutputReadLine()
    $process.BeginErrorReadLine()
    $process
}
Write-Record 'plan.json' $plan
$save = "$root/save"
$config = "$save/config-0.10"
$null = New-Item -ItemType Directory -Path $config -Force
[IO.File]::WriteAllText("$root/intended.xml",$xml)
[IO.File]::Copy("$root/intended.xml","$config/config.tmp")
[IO.File]::Move("$config/config.tmp","$config/config.xml")
if ([IO.File]::ReadAllText("$config/config.xml") -cne $xml) { throw 'Staging failed' }
$changed = $false
$child = $null
$collector = $null
try {
    if ($PowerSaving) {
        $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\Microsoft\DirectX\UserGpuPreferences',$true)
        if (!$key -or $key.GetValueNames() -contains $gamePath) { throw 'Cannot safely stage per-app preference' }
        Write-Record 'gpu-before.json' @{path=$gamePath; previous=$null; intended=$pref}
        $key.SetValue($gamePath,$pref)
        $changed = $true
        if ($key.GetValue($gamePath) -cne $pref) { throw 'Preference readback failed' }
    }
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $hostProcess = [Diagnostics.Process]::GetCurrentProcess()
    $before = $hostProcess.TotalProcessorTime.TotalSeconds
    $child = Start-Isolated $flags $save
    if ($PresentMon) {
        $name = 'Ember' + [guid]::NewGuid().ToString('N')
        $pmArgs = "--process_id $($child.Id) --v1_metrics --session_name $name --terminate_on_proc_exit --timed $TimeoutSeconds --terminate_after_timed --output_file presents.csv"
        $collector = Start-Process -FilePath $PresentMon -ArgumentList $pmArgs -WorkingDirectory $root -WindowStyle Hidden -RedirectStandardError "$root/pm.err" -RedirectStandardOutput "$root/pm.out" -PassThru
    }
    $peak = 0
    $samples = @()
    $counters = @()
    $checked = $false
    while (!$child.WaitForExit(1000)) {
        if ($timer.Elapsed.TotalSeconds -gt $TimeoutSeconds) { throw 'Game timeout' }
        $child.Refresh()
        if (!$child.HasExited) { $peak = [Math]::Max([long]$peak,$child.PeakWorkingSet64) }
        if ($Memory -and !$checked -and $timer.Elapsed.TotalSeconds -ge 12) {
            $checked = $true
            try {
                $category = New-Object Diagnostics.PerformanceCounterCategory 'GPU Process Memory'
                foreach ($instance in $category.GetInstanceNames()) {
                    if ($instance -like "pid_$($child.Id)_*") {
                        foreach ($kind in 'Shared Usage','Dedicated Usage') {
                            $counters += [Diagnostics.PerformanceCounter]::new('GPU Process Memory',$kind,$instance,$true)
                        }
                    }
                }
            } catch { Write-Warning 'GPU process counters unavailable' }
        }
        foreach ($counter in $counters) {
            try {
                $samples += @{t=$timer.Elapsed.TotalSeconds; instance=$counter.InstanceName; kind=$counter.CounterName; bytes=$counter.RawValue}
            } catch { continue }
        }
    }
    $hostProcess.Refresh()
    Write-Record 'exit.json' @{
        pid=$child.Id; exit=$child.ExitCode; wall=$timer.Elapsed.TotalSeconds; peak_ws=$peak
        host_peak_ws=$hostProcess.PeakWorkingSet64; host_cpu_seconds=($hostProcess.TotalProcessorTime.TotalSeconds - $before)
        gpu_samples=$samples
    }
    if ($child.ExitCode -ne 0) { throw 'Game exited with an error' }
    if ($collector) {
        if (!$collector.WaitForExit(15000) -or $collector.ExitCode -ne 0 -or !(Test-Path "$root/presents.csv")) {
            throw 'PresentMon capture incomplete. Inspect private pm.err'
        }
        $first = Get-Content -LiteralPath "$root/presents.csv" -TotalCount 2 | ConvertFrom-Csv
        if (!$first -or $first.ProcessID -ne [string]$child.Id -or !$first.SwapChainAddress -or !$first.MsBetweenPresents) {
            throw 'PresentMon returned no usable process data'
        }
    }
} catch {
    Write-Record 'failure.json' @{message=$_.Exception.Message}
    throw
} finally {
    foreach ($counter in $counters) { $counter.Dispose() }
    if ($child -and !$child.HasExited) { $child.Kill(); $child.WaitForExit() }
    if ($changed) {
        if ($key.GetValue($gamePath) -cne $pref) { throw 'GPU preference conflict. Preserved current value.' }
        $key.DeleteValue($gamePath)
        if ($key.GetValueNames() -contains $gamePath) { throw 'GPU preference restoration failed' }
        Write-Record 'restored.json' @{restored=$true}
    }
}
$renderer = @(Select-String -LiteralPath "$config/stdout.log" -Pattern '(?:OpenGL|Vulkan) renderer: (.+)$')
if (!$renderer.Count) { throw 'Renderer unknown' }
if ($IntelVulkan -and $renderer[-1].Line -notmatch 'Vulkan renderer:') { throw 'Vulkan unavailable' }
if (!(Select-String -LiteralPath "$config/stdout.log" -SimpleMatch 'Reading replay file' |
        Where-Object Line -Match '[/\\]benchmark_black_forest\.replay')) { throw 'Replay unconfirmed' }
$device = $renderer[-1].Matches[0].Groups[1].Value.Trim()
Write-Record 'renderer.json' @{renderer=$device}
if (($IntelVulkan -or $PowerSaving) -and $device -notmatch 'Intel') { throw 'Intel renderer not confirmed' }
[xml]$saved = Get-Content -LiteralPath "$config/config.xml" -Raw
if ($saved.stkconfig.'camera-present'.value -ne '1' -or $saved.stkconfig.GFX.'swap-interval-vsync' -ne '0' -or
    $saved.stkconfig.Video.fullscreen -ne 'false' -or $saved.stkconfig.Video.width -ne $width -or
    $saved.stkconfig.Video.height -ne $height -or $saved.stkconfig.Video.scale_rtts_factor -ne '1.000000') {
    throw 'Unexpected camera, VSync, scale or display mode'
}
$cpu = Get-Item "$config/*.profile-black_forest-cpu-0.csv"
$report = Get-Item "$config/*.perf-report-black_forest.csv"
$result = & $ember stk-native --cpu $cpu.FullName --report $report.FullName --json
if ($LASTEXITCODE) { throw 'Rejected native recording' }
$data = $result | ConvertFrom-Json
$g = $data.graphics
if ($g.'Resolution width' -ne [int]$width -or $g.'Resolution height' -ne [int]$height -or $g.'Render resolution' -ne 1) {
    throw 'Resolution mismatch'
}
if ($data.metrics.total_ms -lt 37000 -or $data.metrics.total_ms -gt 41000) {
    throw 'Unexpected Black Forest native marker duration'
}
if ($saved.stkconfig.GFX.pcss -ne 'false' -or $saved.stkconfig.Video.ssr -ne 'false') {
    throw 'Unexpected PCSS or reflection setting'
}
if ($Profile -eq 'Stock') {
    $expected = @{
        'Dynamic lighting'=1; 'Particle effects'=2; 'Animated characters'=1; 'Geometry Detail'=2
        Bloom=0; Glow=0; 'Light Shaft'=0; 'Anti-Aliasing (MLAA)'=0; SSAO=0
        'Anisotropic Filtering'=4; 'Shadow Resolution'=0; 'Light scattering'=0; 'Degraded IBL'=1
        'HD Textures'=1; 'HQ Mipmap'=0
    }
} else {
    $expected = @{
        'Dynamic lighting'=0; 'Particle effects'=1; 'Animated characters'=0; 'Geometry Detail'=0
        Bloom=0; Glow=0; 'Light Shaft'=0; 'Anti-Aliasing (MLAA)'=0; SSAO=0
        'Anisotropic Filtering'=4; 'Shadow Resolution'=0; 'Light scattering'=0; 'Degraded IBL'=1
        'HD Textures'=2; 'HQ Mipmap'=0
    }
    if ($Profile -eq 'ReducedAF') { $expected['Anisotropic Filtering']=if ($IntelVulkan) {2} else {0} }
}
$expected['Motion Blur']=0
$expected['Depth of Field']=0
$expected['Texture compression']=1
foreach ($field in $expected.Keys) {
    if ($g.$field -ne $expected[$field]) { throw "Unexpected effective $field" }
}
Write-Record 'native.json' $data
$data.metrics
