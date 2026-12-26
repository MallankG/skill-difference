# Installs Skill Difference on Windows, for this user only.
#
#   $env:VERSION = "v0.1.0"       installs this version instead of the latest one
#   $env:INSTALL_DIR = "C:\path"  installs here instead of the default folder
#   $env:BASE_URL = "..."         downloads from here instead of GitHub, for testing

# Everything is in a function, so a download of this script that stops halfway
# runs nothing. The function also keeps these settings out of the person's
# terminal.
function Install-SkillDifference {
    $ErrorActionPreference = "Stop"
    # The progress bar makes downloads very slow in Windows PowerShell 5.1.
    $ProgressPreference = "SilentlyContinue"
    if ($PSVersionTable.PSVersion.Major -lt 6) {
        [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    }

    $name = "skill-difference"
    # There is one Windows build. Windows 11 on ARM can run it too.
    $target = "x86_64-pc-windows-msvc"
    $archive = "$name-$target.zip"
    $base = if ($env:BASE_URL) { $env:BASE_URL } else { "https://github.com/MallankG/skill-difference/releases" }
    $version = if ($env:VERSION) { $env:VERSION } else { "latest" }
    $folder = if ($env:INSTALL_DIR) { $env:INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA "Programs\skill-difference" }
    $from = if ($version -eq "latest") { "$base/latest/download" } else { "$base/download/v$($version -replace '^v', '')" }

    $temporary = Join-Path ([IO.Path]::GetTempPath()) "skill-difference-$([Guid]::NewGuid())"
    New-Item -ItemType Directory -Path $temporary | Out-Null
    try {
        Write-Host "Downloading $archive ($version)"
        $zip = Join-Path $temporary $archive
        $sums = Join-Path $temporary "SHA256SUMS"
        Invoke-WebRequest -UseBasicParsing -Uri "$from/$archive" -OutFile $zip
        Invoke-WebRequest -UseBasicParsing -Uri "$from/SHA256SUMS" -OutFile $sums

        $expected = $null
        foreach ($line in Get-Content $sums) {
            $sum, $file = $line -split '\s+\*?', 2
            if ($file -eq $archive) { $expected = $sum }
        }
        if (-not $expected) { throw "SHA256SUMS does not name $archive. Nothing was installed." }
        $found = (Get-FileHash -Algorithm SHA256 -Path $zip).Hash
        if ($found -ne $expected) { throw "The download does not match its SHA-256 sum. Nothing was installed." }

        Expand-Archive -Path $zip -DestinationPath $temporary
        $program = Join-Path $temporary "$name-$target\$name.exe"
        & $program --version | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "The program does not run on this computer. Nothing was installed." }

        New-Item -ItemType Directory -Force -Path $folder | Out-Null
        $installed = Join-Path $folder "$name.exe"
        try {
            Copy-Item -Force -Path $program -Destination $installed
        } catch {
            throw "Could not write $installed. Stop Skill Difference if it is running, then try again."
        }
        Write-Host "Installed $(& $installed --version) in $folder"

        if (($env:Path -split ';') -contains $folder) {
            Write-Host "Start it with: $name"
        } else {
            Write-Host ""
            Write-Host "$folder is not in your PATH, the list of folders your terminal searches for programs."
            Write-Host "To add it, run this, then open a new terminal:"
            Write-Host ""
            Write-Host "  [Environment]::SetEnvironmentVariable('Path', [Environment]::GetEnvironmentVariable('Path', 'User') + ';$folder', 'User')"
        }
    } finally {
        Remove-Item -Recurse -Force -Path $temporary
    }
}

Install-SkillDifference
