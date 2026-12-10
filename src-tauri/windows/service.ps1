param([Parameter(Mandatory)][ValidateSet('stop','install','uninstall')][string]$Verb)
$ErrorActionPreference = 'Stop'
$name = 'mqvpn'
$dir = $PSScriptRoot
function Invoke-Native { & $args[0] $args[1..($args.Count - 1)] | Out-Null; if ($LASTEXITCODE -ne 0) { throw "$($args -join ' ') failed: $LASTEXITCODE" } }
function Wait-Status($s) { (Get-Service $name).WaitForStatus($s, [TimeSpan]::FromSeconds(30)) }
function Stop-Mqvpn {
    $svc = Get-Service $name -ErrorAction SilentlyContinue
    if (-not $svc -or $svc.Status -eq 'Stopped') { return }
    if ($svc.Status -ne 'StopPending') { & sc.exe stop $name | Out-Null }   # exit code ignored: Wait-Status below decides
    Wait-Status 'Stopped'
}
switch ($Verb) {
    'stop' { Stop-Mqvpn }
    'install' {
        # the service runs as SYSTEM: its files must be where only administrators can write
        $roots = @($env:ProgramW6432, $env:ProgramFiles, ${env:ProgramFiles(x86)}) | Where-Object { $_ }
        if (-not ($roots | Where-Object { $dir.StartsWith($_ + '\', [StringComparison]::OrdinalIgnoreCase) })) { throw "mqvpn must be installed under $($roots[0]), not $dir" }
        # not `net localgroup mqvpn 2>$null`: under 'Stop', Windows PowerShell 5.1 ends the script on a native command's redirected stderr
        if (-not (Get-CimInstance Win32_Group -Filter "LocalAccount=TRUE AND Name='$name'")) { Invoke-Native net.exe localgroup $name /add }
        $bin = '"{0}\mqvpn.exe" --service --config "{0}\desktop.conf"' -f $dir
        if (Get-Service $name -ErrorAction SilentlyContinue) {
            Stop-Mqvpn
            $r = Get-CimInstance Win32_Service -Filter "Name='$name'" | Invoke-CimMethod -MethodName Change -Arguments @{ PathName = $bin; StartMode = 'Automatic' }
            if ($r.ReturnValue -ne 0) { throw "cannot update the service: $($r.ReturnValue)" }
        } else {
            New-Service -Name $name -BinaryPathName $bin -StartupType Automatic | Out-Null
        }
        Invoke-Native sc.exe failure $name reset= 86400 actions= restart/5000/restart/5000//
        Invoke-Native sc.exe failureflag $name 1
        & sc.exe start $name | Out-Null                                     # exit code ignored: Wait-Status below decides
        Wait-Status 'Running'
    }
    'uninstall' {
        Stop-Mqvpn
        if (Get-Service $name -ErrorAction SilentlyContinue) { Invoke-Native sc.exe delete $name }
    }
}
