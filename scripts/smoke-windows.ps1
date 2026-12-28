# ContextMD synthetic Windows smoke test; run on a clean offline VM as a
# standard user. Does not alter global settings, real workspaces or network.
# SPDX-License-Identifier: GPL-3.0-only
param(
  [Parameter(Mandatory=$true)][string]$McpExe,
  [Parameter(Mandatory=$true)][string]$CliExe,
  [string]$GitExe = ""
)
$ErrorActionPreference = "Stop"
$McpExe = (Resolve-Path -LiteralPath $McpExe).Path
$CliExe = (Resolve-Path -LiteralPath $CliExe).Path
if ($GitExe) { $GitExe = (Resolve-Path -LiteralPath $GitExe).Path }
$os = Get-CimInstance Win32_OperatingSystem
Write-Host "OS: $($os.Caption) Build $($os.BuildNumber); x64=$([Environment]::Is64BitOperatingSystem)"
if (-not [Environment]::Is64BitOperatingSystem) { throw "Expected Windows x64" }
if ($os.BuildNumber -ne "17763") { Write-Warning "This smoke test is running on a Windows build other than Windows 10 1809 (17763)." }
if ($GitExe -and (Get-Process contextmd-desktop -ErrorAction SilentlyContinue)) {
  throw "Close ContextMD desktop normally before Git/MCP standalone smoke."
}
$tmp = Join-Path ([IO.Path]::GetTempPath()) ("contextmd-smoke-" + [Guid]::NewGuid().ToString("N"))
$root = Join-Path $tmp "研发空间"
$project = Join-Path $root "项目"
$config = Join-Path $tmp "contextmd-mcp.json"
New-Item -ItemType Directory -Path $project -Force | Out-Null
$grant = @{ id="demo"; root=$root }
if ($GitExe) { $grant.git = @{ mode="auto"; executable=$GitExe; initialize=$true; quiet_seconds=30 } }
$registry = @{ state_dir=(Join-Path $tmp "state"); workspaces=@($grant) }
[IO.File]::WriteAllText($config, ($registry | ConvertTo-Json -Depth 10), (New-Object Text.UTF8Encoding($false)))
$p = $null
$writer = $null
try {
  & $CliExe --version
  if ($LASTEXITCODE -ne 0) { throw "CLI --version failed" }
  $psi = New-Object Diagnostics.ProcessStartInfo
  $psi.FileName = $McpExe
  $psi.Arguments = '--config "' + $config + '"'
  $psi.UseShellExecute = $false
  $psi.RedirectStandardInput = $true
  $psi.RedirectStandardOutput = $true
  $psi.RedirectStandardError = $true
  $psi.StandardOutputEncoding = [Text.Encoding]::UTF8
  $p = [Diagnostics.Process]::Start($psi)
  $writer = New-Object IO.StreamWriter($p.StandardInput.BaseStream, (New-Object Text.UTF8Encoding($false)))
  $writer.NewLine = "`n"
  $writer.AutoFlush = $true
  function Send-Rpc($payload) {
    $writer.WriteLine(($payload | ConvertTo-Json -Compress -Depth 20))
    if ($payload.ContainsKey("id")) {
      $task = $p.StandardOutput.ReadLineAsync()
      if (-not $task.Wait(15000)) { throw "MCP response timeout" }
      if (-not $task.Result) { throw "MCP process returned no response" }
      $response = $task.Result | ConvertFrom-Json
      if ($response.id -ne $payload.id) { throw "MCP response id mismatch" }
      if ($response.error) { throw ("MCP RPC error: " + ($response.error | ConvertTo-Json -Compress)) }
      return $response.result
    }
  }
  function Call-Tool($id,$name,$arguments) {
    Send-Rpc @{ jsonrpc="2.0"; id=$id; method="tools/call"; params=@{ name=$name; arguments=$arguments } }
  }
  $init = Send-Rpc @{jsonrpc="2.0";id=1;method="initialize";params=@{protocolVersion="2025-11-25";capabilities=@{};clientInfo=@{name="offline-smoke";version="1"}}}
  if ($init.serverInfo.name -ne "contextmd-mcp") { throw "Unexpected server" }
  Send-Rpc @{jsonrpc="2.0";method="notifications/initialized"}
  $list = Send-Rpc @{jsonrpc="2.0";id=2;method="tools/list"}
  if ($list.tools.Count -ne 7) { throw "Expected seven MCP tools" }
  $path = "项目/需求.md"
  $write = Call-Tool 3 "write" @{workspace="demo";path=$path;content="# 需求`n保留配置"}
  if ($write.isError) { throw "write error" }
  $rev = $write.structuredContent.revision
  $read = Call-Tool 4 "read" @{workspace="demo";path=$path}
  if ($read.isError -or $read.structuredContent.revision -ne $rev) { throw "read mismatch" }
  $patch = Call-Tool 5 "patch" @{workspace="demo";path=$path;expected_revision=$rev;old="保留";new="保存"}
  if ($patch.isError) { throw "patch error" }
  $stale = Call-Tool 6 "append" @{workspace="demo";path=$path;expected_revision=$rev;content="bad"}
  if (-not $stale.isError) { throw "Stale revision not rejected" }
  $found = Call-Tool 7 "search" @{workspace="demo";query="保存配置";phrase=$true}
  if ($found.isError -or $found.structuredContent.hits[0].path -ne $path) { throw "Chinese search mismatch" }
  $gitStatus = "not tested (Git executable absent)"
  if ($GitExe) {
    $deadline = [DateTime]::UtcNow.AddSeconds(55)
    $commit = ""
    while ([DateTime]::UtcNow -lt $deadline) {
      $commit = & $GitExe -C $root rev-parse --verify HEAD 2>$null
      if ($LASTEXITCODE -eq 0 -and $commit) { break }
      Start-Sleep -Milliseconds 500
    }
    if (-not $commit) { throw "No actual Git commit observed" }
    $gitStatus = "local commit " + $commit
  }
  Write-Host "PASS: actual CLI version, independent MCP initialize/seven tools, Chinese path, write/read/patch, conflict rejection, indexed search."
  Write-Host "Git: $gitStatus"
  Write-Host "Desktop GUI/installer still require manual independent verification."
} finally {
  if ($p) {
    try { if ($writer) { $writer.Close() } else { $p.StandardInput.Close() } } catch {}
    if (-not $p.WaitForExit(5000)) { $p.Kill(); $p.WaitForExit() }
    $p.Dispose()
  }
  if (Test-Path -LiteralPath $tmp) { Remove-Item -LiteralPath $tmp -Force -Recurse }
}
