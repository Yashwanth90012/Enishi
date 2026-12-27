# Dot-source from the project root in PowerShell 7 after cargo build --locked.
# Credentials are held in this shell and passed to child workers on stdin.
function Invoke-EnishiControl {
    param([hashtable]$Request)
    $headers = @{ Authorization = "Bearer $($script:enishiSession.admin)" }
    Invoke-RestMethod -Method Post -Uri "$script:enishiBase/live/$($script:enishiSession.session)/control" -Headers $headers -ContentType application/json -Body ($Request | ConvertTo-Json -Depth 10 -Compress) -TimeoutSec 8
}

function Start-EnishiWorker {
    param([string]$Role, [int]$Delay = 200)
    $grant = Invoke-EnishiControl @{op='invite';role=$Role}
    $info = [System.Diagnostics.ProcessStartInfo]::new()
    $info.FileName = $script:enishiExe
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardInput = $true
    $info.RedirectStandardOutput = $true
    foreach ($part in @('worker','--role',$Role,'--port',$script:enishiPort,'--session',$script:enishiSession.session,'--delay-ms',$Delay)) {
        $info.ArgumentList.Add([string]$part)
    }
    $process = [System.Diagnostics.Process]::Start($info)
    $script:enishiChildren.Add($process)
    $process.BeginOutputReadLine()
    $process.StandardInput.WriteLine($grant.ticket)
    $process.StandardInput.Close()
    Write-Host "$Role started with PID $($process.Id)"
}

function Start-EnishiNetwork {
    param([int]$Port = 8000, [string[]]$Roles = @('coach','analyst','specialist','fin','supply','dock','abacus','rogue','fan1','fan2'))
    if ($script:enishiChildren.Count -gt 0) { throw 'Stop the previous worker group first' }
    $binary = if ($IsWindows) { './target/debug/enishi.exe' } else { './target/debug/enishi' }
    $script:enishiExe = (Resolve-Path -LiteralPath $binary -ErrorAction Stop).Path
    $script:enishiPort = $Port
    $script:enishiBase = "http://127.0.0.1:$Port"
    $script:enishiChildren = [System.Collections.Generic.List[System.Diagnostics.Process]]::new()
    $script:enishiSession = Invoke-RestMethod -Uri "$script:enishiBase/live" -Method Post -ContentType application/json -Body '{}' -TimeoutSec 8
    foreach ($role in $Roles) { Start-EnishiWorker $role }
    for ($i=0; $i -lt 80; $i++) {
        $state = Invoke-EnishiControl @{op='status'}
        if (@($Roles | Where-Object { !$state.agents.$_.profile.available }).Count -eq 0) {
            Write-Host "Online workers $($Roles.Count)"
            return
        }
        Start-Sleep -Milliseconds 200
    }
    throw 'Workers did not enroll in time'
}

function Invoke-EnishiDemo {
    param([string]$Domain='education',[string]$Case='standard',[string]$Probe)
    $request = @{op='start';workflow=@{domain=$Domain;case=$Case}}
    if ($Probe) { $request.probe = $Probe }
    $run = Invoke-EnishiControl $request
    for ($i=0; $i -lt 180; $i++) {
        $state = Invoke-EnishiControl @{op='status'}
        if ($state.current.state -ne 'running') { break }
        Start-Sleep -Milliseconds 250
    }
    if ($state.current.state -eq 'running') { throw 'Run still active' }
    $headers = @{Authorization="Bearer $($script:enishiSession.admin)"}
    $body = @{op='receipt';run=$run.id} | ConvertTo-Json -Compress
    $null = New-Item -ItemType Directory -Force -Path receipts,.enishi
    $file = "receipts/$($run.id).json"
    Invoke-WebRequest -Uri "$script:enishiBase/live/$($script:enishiSession.session)/control" -Method Post -ContentType application/json -Headers $headers -Body $body -OutFile $file -TimeoutSec 8
    Set-Content -LiteralPath ".enishi/$($run.id).pub" -Value $script:enishiSession.authority -Encoding utf8NoBOM
    & $script:enishiExe verify $file
    if ($LASTEXITCODE -ne 0) { throw 'Receipt verification failed' }
    Write-Host "$file $($state.current.state)"
    $receipt = Get-Content -Raw -LiteralPath $file | ConvertFrom-Json
    foreach ($event in $receipt.events) {
        $detail = $event.detail
        if ($event.kind -eq 'network' -and $detail.response -ne 'accepted') {
            Write-Host "$($detail.actor) $($detail.response), target $($detail.target) $($detail.before.score) -> $($detail.after.score)"
        }
    }
}

function Stop-EnishiWorkers {
    foreach ($process in $script:enishiChildren) {
        if (!$process.HasExited) { $process.Kill(); $process.WaitForExit() }
        $process.Dispose()
    }
    $script:enishiChildren = $null
    $script:enishiSession = $null
}
