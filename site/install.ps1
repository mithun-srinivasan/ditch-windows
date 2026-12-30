# Installs ditch-windows for the current user:
#   irm https://mithun-srinivasan.github.io/ditch-windows/install.ps1 | iex
# No administrator rights needed. To uninstall, delete the folder below.
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $arch = if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64' -or $env:PROCESSOR_ARCHITEW6432 -eq 'ARM64') { 'arm64' } else { 'x64' }
    $file = "ditch-windows-$arch.zip"
    $base = 'https://github.com/mithun-srinivasan/ditch-windows/releases/latest/download'
    $dir = Join-Path $env:LOCALAPPDATA 'Programs\ditch-windows'
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid())
    New-Item -ItemType Directory $tmp | Out-Null
    try {
        Write-Host "Downloading $file"
        Invoke-WebRequest "$base/$file" -OutFile "$tmp\$file" -UseBasicParsing
        Invoke-WebRequest "$base/SHA256SUMS" -OutFile "$tmp\SHA256SUMS" -UseBasicParsing
        $line = Get-Content "$tmp\SHA256SUMS" | Where-Object { $_ -match "\s\*?$([regex]::Escape($file))$" }
        $actual = (Get-FileHash "$tmp\$file" -Algorithm SHA256).Hash
        if (-not $line -or ($line -split '\s+')[0] -ne $actual) { throw 'The download does not match its checksum. Nothing was installed.' }
        New-Item -ItemType Directory -Force $dir | Out-Null
        Expand-Archive "$tmp\$file" $dir -Force
    } finally {
        Remove-Item -Recurse -Force $tmp
    }

    # Edit PATH through the registry so entries such as %USERPROFILE% survive.
    $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
    $path = [string]$key.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
    if (($path -split ';') -notcontains $dir) {
        $key.SetValue('Path', ((@($path.TrimEnd(';'), $dir) -ne '') -join ';'), 'ExpandString')
        # Setting any variable this way tells open programs that PATH changed.
        [Environment]::SetEnvironmentVariable('DITCH_WINDOWS_INSTALL', $null, 'User')
    }
    $key.Close()
    if (($env:Path -split ';') -notcontains $dir) { $env:Path += ";$dir" }
    Write-Host "Installed to $dir"
    Write-Host 'Run ditch-windows to start, or ditch-windows demo to try it on made-up data.'
}
