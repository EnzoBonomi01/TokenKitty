# A private copy for TokenKitty. Never change the user's shell, PATH or existing installation.
# Each `stage`, `size` and `got` line on stdout drives the progress shown in the setup window.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
function Report([string]$line) { [Console]::Out.WriteLine($line); [Console]::Out.Flush() }
Report 'stage manifest'
$arch = if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64' -or $env:PROCESSOR_ARCHITEW6432 -eq 'ARM64') { 'arm64' } else { 'amd64' }
$manifest = Invoke-RestMethod -Uri ('https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests/windows_' + $arch + '.json') -TimeoutSec 20
$url = [Uri]$manifest.url
if ($url.Scheme -ne 'https' -or $url.Host -ne 'storage.googleapis.com' -or $manifest.sha512 -notmatch '^[a-f0-9]{128}$') {
    throw 'Invalid Google release manifest'
}
Report 'stage download'
$dir = Join-Path $env:LOCALAPPDATA 'TokenKitty\bin'
[IO.Directory]::CreateDirectory($dir) | Out-Null
$tmp = Join-Path $dir ('agy-' + $PID + '.tmp')
try {
    $request = [Net.WebRequest]::Create($url)
    $request.Timeout = 30000
    $request.ReadWriteTimeout = 30000
    $response = $request.GetResponse()
    try {
        $total = $response.ContentLength
        Report ('size ' + $total)
        $source = $response.GetResponseStream()
        $target = [IO.File]::Create($tmp)
        try {
            $buffer = New-Object byte[] 262144
            $done = [long]0
            $reported = [long]0
            while (($read = $source.Read($buffer, 0, $buffer.Length)) -gt 0) {
                $target.Write($buffer, 0, $read)
                $done += $read
                if ($done - $reported -ge 1048576) {
                    Report ('got ' + $done)
                    $reported = $done
                }
            }
            Report ('got ' + $done)
        } finally {
            $target.Dispose()
            $source.Dispose()
        }
    } finally {
        $response.Dispose()
    }
    if ($total -gt 0 -and $done -ne $total) {
        throw 'Antigravity CLI download ended early'
    }
    Report 'stage verify'
    if ((Get-FileHash -Algorithm SHA512 -LiteralPath $tmp).Hash -ne $manifest.sha512) {
        throw 'Antigravity CLI checksum mismatch'
    }
    Report 'stage save'
    Move-Item -LiteralPath $tmp -Destination (Join-Path $dir 'agy.exe') -Force
} finally {
    if (Test-Path -LiteralPath $tmp) { Remove-Item -LiteralPath $tmp -Force }
}
