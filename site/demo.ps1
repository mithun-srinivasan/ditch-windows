# Shows ditch-windows with made-up data, and leaves nothing behind:
#   irm https://mithun-srinivasan.github.io/ditch-windows/demo.ps1 | iex
# It installs nothing, and does not read or change any of your files.
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $arch = if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64' -or $env:PROCESSOR_ARCHITEW6432 -eq 'ARM64') { 'arm64' } else { 'x64' }
    $file = "ditch-windows-$arch.zip"
    $base = 'https://github.com/mithun-srinivasan/ditch-windows/releases/latest/download'
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid())
    $before = $env:DITCH_WINDOWS_HOME
    New-Item -ItemType Directory $tmp | Out-Null
    try {
        Write-Host 'Getting the demo ready. Nothing is installed.'
        Invoke-WebRequest "$base/$file" -OutFile "$tmp\$file" -UseBasicParsing
        Invoke-WebRequest "$base/SHA256SUMS" -OutFile "$tmp\SHA256SUMS" -UseBasicParsing
        $line = Get-Content "$tmp\SHA256SUMS" | Where-Object { $_ -match "\s\*?$([regex]::Escape($file))$" }
        $actual = (Get-FileHash "$tmp\$file" -Algorithm SHA256).Hash
        if (-not $line -or ($line -split '\s+')[0] -ne $actual) { throw 'The download does not match its checksum. Nothing was started.' }
        Expand-Archive "$tmp\$file" $tmp -Force
        $env:DITCH_WINDOWS_HOME = "$tmp\state"
        if ([Console]::IsOutputRedirected -or [Console]::IsInputRedirected) {
            & "$tmp\ditch-windows.exe" demo --apply
        } else {
            & "$tmp\ditch-windows.exe" demo --interactive
        }
    } finally {
        $env:DITCH_WINDOWS_HOME = $before
        Remove-Item -Recurse -Force $tmp
    }
    Write-Host "`nThat was the demo. Everything it used has been deleted."
    Write-Host 'Get the real one: https://mithun-srinivasan.github.io/ditch-windows/'
}
