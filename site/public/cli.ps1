# Install only the `hide` CLI binary for this user from the latest stable
# with-hide/hide release's device bundle. Starts no app, daemon or service.
# Works in Windows PowerShell 5.1 and PowerShell 7+.
#
# Environment overrides (for tests and release candidates):
#   HIDE_GET_DIR         destination folder (default: %LOCALAPPDATA%\hide\bin)
#   HIDE_GET_VERSION     release version to install (e.g. 1.4.3 or v1.4.3)
#   HIDE_GET_BUNDLE_DIR  local folder with device-bundles.json and the bundle archive

& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'

    if ($PSVersionTable.PSEdition -ne 'Core') {
        [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    }

    $BaseUrl = 'https://github.com/with-hide/hide'
    $ManifestName = 'device-bundles.json'
    $ManifestFormat = 4
    $BinaryName = 'hide.exe'

    function Fail([string]$Message) {
        throw "hide install: $Message"
    }

    function Detect-Platform {
        $rawArch = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
        switch ($rawArch.ToUpperInvariant()) {
            'AMD64' { return 'windows-x86_64' }
            'ARM64' { Fail 'Windows ARM devices are not supported yet; hide ships for Windows x64 PCs only' }
            default { Fail "unsupported Windows architecture: $rawArch (hide ships for Windows x64 PCs only)" }
        }
    }

    function Validate-Version([string]$Version, [bool]$StrictStable) {
        if ([string]::IsNullOrWhiteSpace($Version)) {
            Fail 'empty release version'
        }
        if ($Version.Contains('..') -or $Version.Contains('/') -or $Version.Contains('\')) {
            Fail "invalid release version: $Version"
        }
        if ($StrictStable) {
            if ($Version -notmatch '^[0-9]+\.[0-9]+\.[0-9]+$') {
                Fail "latest release version is not a stable version: $Version"
            }
        } else {
            if ($Version -notmatch '^[0-9][0-9A-Za-z._-]*$') {
                Fail "invalid release version: $Version"
            }
        }
    }

    function Assert-Sha256Hex([string]$Value, [string]$Label) {
        if ($Value -notmatch '^[0-9a-f]{64}$') {
            Fail "invalid $Label in $ManifestName"
        }
    }

    function Get-Sha256Hex([string]$FilePath) {
        return (Get-FileHash -Algorithm SHA256 -LiteralPath $FilePath).Hash.ToLowerInvariant()
    }

    function Download-File([string]$Url, [string]$DestPath) {
        $current = [Uri]$Url
        $deadline = [System.Diagnostics.Stopwatch]::StartNew()
        $maxWholeSec = 1800
        $stallMs = 30000
        $maxRedirects = 10

        for ($hop = 0; $hop -le $maxRedirects; $hop++) {
            if ($current.Scheme -ne 'https') {
                Fail "refusing non-HTTPS download URL: $($current.AbsoluteUri)"
            }
            if ($deadline.Elapsed.TotalSeconds -ge $maxWholeSec) {
                Fail "download timed out after ${maxWholeSec}s: $Url"
            }

            $req = [System.Net.HttpWebRequest]::Create($current)
            $req.Method = 'GET'
            $req.AllowAutoRedirect = $false
            $req.Timeout = $stallMs
            $req.ReadWriteTimeout = $stallMs
            $req.UserAgent = 'hide-cli-installer'

            $resp = $null
            try {
                try {
                    $resp = [System.Net.HttpWebResponse]$req.GetResponse()
                } catch [System.Net.WebException] {
                    if ($_.Exception.Response -is [System.Net.HttpWebResponse]) {
                        $resp = [System.Net.HttpWebResponse]$_.Exception.Response
                    } else {
                        Fail "download failed ($($current.AbsoluteUri)): $($_.Exception.Message)"
                    }
                }

                $code = [int]$resp.StatusCode
                if ($code -in @(301, 302, 303, 307, 308)) {
                    $loc = $resp.Headers['Location']
                    if ([string]::IsNullOrWhiteSpace($loc)) {
                        Fail "redirect without Location header from $($current.AbsoluteUri)"
                    }
                    $nextUri = $null
                    if (-not [Uri]::TryCreate($current, $loc, [ref]$nextUri)) {
                        Fail "invalid redirect URL: $loc"
                    }
                    if ($nextUri.Scheme -ne 'https') {
                        Fail "refusing redirect to non-HTTPS URL: $($nextUri.AbsoluteUri)"
                    }
                    $current = $nextUri
                    continue
                }

                if ($code -lt 200 -or $code -ge 300) {
                    Fail "download failed ($($current.AbsoluteUri)): HTTP $code"
                }

                $inStream = $resp.GetResponseStream()
                if ($inStream.CanTimeout) {
                    $inStream.ReadTimeout = $stallMs
                }
                $outStream = [System.IO.File]::Open($DestPath, [System.IO.FileMode]::Create, [System.IO.FileAccess]::Write, [System.IO.FileShare]::None)
                try {
                    $buffer = New-Object byte[] 65536
                    while ($true) {
                        if ($deadline.Elapsed.TotalSeconds -ge $maxWholeSec) {
                            Fail "download timed out after ${maxWholeSec}s: $Url"
                        }
                        $read = $inStream.Read($buffer, 0, $buffer.Length)
                        if ($read -le 0) { break }
                        $outStream.Write($buffer, 0, $read)
                    }
                } finally {
                    $outStream.Dispose()
                    $inStream.Dispose()
                }
                return
            } catch {
                if ($_.Exception.Message -like 'hide install:*') { throw }
                Fail "download failed ($($current.AbsoluteUri)): $($_.Exception.Message)"
            } finally {
                if ($null -ne $resp) { $resp.Dispose() }
            }
        }
        Fail "too many redirects downloading $Url"
    }

    function Find-Tar {
        $sysTar = if ($env:SystemRoot) { Join-Path $env:SystemRoot 'System32\tar.exe' } else { $null }
        if ($sysTar -and (Test-Path -LiteralPath $sysTar -PathType Leaf)) {
            return $sysTar
        }
        $cmd = Get-Command tar.exe -ErrorAction SilentlyContinue
        if ($cmd) {
            return $cmd.Source
        }
        Fail 'need tar.exe (included with Windows 10 1803 and later) to extract hide.exe'
    }

    function Normalize-Dir([string]$Dir) {
        if ([string]::IsNullOrWhiteSpace($Dir)) { return '' }
        $trimmed = $Dir.Trim().Trim('"')
        if ([string]::IsNullOrWhiteSpace($trimmed)) { return '' }
        try {
            return [System.IO.Path]::GetFullPath($trimmed).TrimEnd('\', '/')
        } catch {
            return $trimmed.TrimEnd('\', '/')
        }
    }

    function Test-DirInPath([string]$Dir) {
        $needle = Normalize-Dir $Dir
        if (-not $env:Path) { return $false }
        foreach ($entry in ($env:Path -split ';')) {
            if ((Normalize-Dir $entry).Equals($needle, [System.StringComparison]::OrdinalIgnoreCase)) {
                return $true
            }
        }
        return $false
    }

    function Print-PathHint([string]$Dir, [string]$BinPath) {
        Write-Output ''
        Write-Output "$Dir is not on your PATH."
        Write-Output 'For this terminal:'
        Write-Output "  `$env:Path = `"$Dir;`$env:Path`""
        Write-Output 'To keep it in new terminals, add that folder to your user Path in "Edit environment variables for your account".'
        Write-Output 'Or run it directly:'
        Write-Output "  `"$BinPath`""
    }

    $workDir = $null
    $stagedBin = $null

    try {
        $platform = Detect-Platform
        $tarExe = Find-Tar

        if (-not $env:HIDE_GET_DIR) {
            $userHome = if ($env:USERPROFILE) { $env:USERPROFILE } else { $HOME }
            if ($userHome) {
                # Hide's own command: hide.exe beside its hide.shim, or the
                # hide.cmd an earlier Hide wrote.
                $kitDir = Join-Path $userHome '.local\bin'
                $kitCommand = Join-Path $kitDir 'hide.exe'
                $kitShim = Join-Path $kitDir 'hide.shim'
                $earlierShim = Join-Path $kitDir 'hide.cmd'
                $kitFiles = $null
                if ((Test-Path -LiteralPath $kitCommand -PathType Leaf) -and (Test-Path -LiteralPath $kitShim -PathType Leaf)) {
                    $kitFiles = @($kitCommand, $kitShim)
                } elseif (Test-Path -LiteralPath $earlierShim -PathType Leaf) {
                    $kitFiles = @($earlierShim)
                }
                if ($kitFiles) {
                    $quoted = ($kitFiles | ForEach-Object { "`"$_`"" }) -join ' and '
                    Write-Output "hide is already installed at $($kitFiles[0]) (managed by Hide); leaving it unchanged."
                    Write-Output "If Hide was removed from this computer, delete $quoted and run this command again."
                    if (-not (Test-DirInPath $kitDir)) {
                        Print-PathHint $kitDir $kitFiles[0]
                    }
                    return
                }
            }
        }

        $installDir = if ($env:HIDE_GET_DIR) {
            $env:HIDE_GET_DIR
        } else {
            if (-not $env:LOCALAPPDATA) {
                Fail 'LOCALAPPDATA is not set; set LOCALAPPDATA or HIDE_GET_DIR'
            }
            Join-Path $env:LOCALAPPDATA 'hide\bin'
        }

        $destBin = Join-Path $installDir $BinaryName
        if (Test-Path -LiteralPath $destBin -PathType Container) {
            Fail "$destBin is a directory; choose another folder with HIDE_GET_DIR"
        }

        $reqVersion = $null
        if ($env:HIDE_GET_VERSION) {
            $reqVersion = $env:HIDE_GET_VERSION -replace '^v', ''
            Validate-Version $reqVersion $false
        }

        $bundleDir = $env:HIDE_GET_BUNDLE_DIR

        $workDir = Join-Path ([System.IO.Path]::GetTempPath()) ('hide-install-' + [guid]::NewGuid().ToString('N'))
        New-Item -ItemType Directory -Force -Path $workDir | Out-Null

        $manifestPath = Join-Path $workDir $ManifestName
        if ($bundleDir) {
            $localManifest = Join-Path $bundleDir $ManifestName
            if (-not (Test-Path -LiteralPath $localManifest -PathType Leaf)) {
                Fail "manifest not found in bundle folder: $localManifest"
            }
            Copy-Item -LiteralPath $localManifest -Destination $manifestPath -Force
        } else {
            $manifestUrl = if ($reqVersion) {
                "$BaseUrl/releases/download/v$reqVersion/$ManifestName"
            } else {
                "$BaseUrl/releases/latest/download/$ManifestName"
            }
            Download-File $manifestUrl $manifestPath
        }

        try {
            $manifest = Get-Content -LiteralPath $manifestPath -Raw -Encoding UTF8 | ConvertFrom-Json
        } catch {
            Fail "could not parse $ManifestName`: $($_.Exception.Message)"
        }

        if ($null -eq $manifest -or $manifest.format -ne $ManifestFormat) {
            Fail "unsupported $ManifestName format: $($manifest.format) (expected $ManifestFormat)"
        }

        $manifestVersion = [string]$manifest.version
        $strictStable = (-not $bundleDir) -and (-not $reqVersion)
        Validate-Version $manifestVersion $strictStable

        if ($reqVersion -and $manifestVersion -ne $reqVersion) {
            Fail "$ManifestName version ($manifestVersion) does not match requested version ($reqVersion)"
        }

        $platProp = if ($manifest.platforms) { $manifest.platforms.PSObject.Properties[$platform] } else { $null }
        if ($null -eq $platProp -or $null -eq $platProp.Value) {
            Fail "no hide bundle for $platform in release $manifestVersion"
        }
        $platEntry = $platProp.Value

        $expectedArchiveSha = [string]$platEntry.sha256
        Assert-Sha256Hex $expectedArchiveSha 'archive sha256'

        $assetName = "hide-device-$platform-$manifestVersion.tar.gz"
        $archiveWorkPath = Join-Path $workDir $assetName
        if ($bundleDir) {
            $localArchive = Join-Path $bundleDir $assetName
            if (-not (Test-Path -LiteralPath $localArchive -PathType Leaf)) {
                Fail "bundle archive not found: $localArchive"
            }
            $archiveCheckPath = $localArchive
        } else {
            $archiveUrl = "$BaseUrl/releases/download/v$manifestVersion/$assetName"
            Download-File $archiveUrl $archiveWorkPath
            $archiveCheckPath = $archiveWorkPath
        }

        $actualArchiveSha = Get-Sha256Hex $archiveCheckPath
        if ($actualArchiveSha -ne $expectedArchiveSha) {
            Fail "checksum mismatch for $assetName (expected $expectedArchiveSha, got $actualArchiveSha)"
        }

        if ($archiveCheckPath -ne $archiveWorkPath) {
            Copy-Item -LiteralPath $archiveCheckPath -Destination $archiveWorkPath -Force
        }

        $extractDir = Join-Path $workDir 'extract'
        New-Item -ItemType Directory -Force -Path $extractDir | Out-Null

        # Pass only relative paths to tar so both Windows bsdtar and GNU tar work.
        Push-Location -LiteralPath $extractDir
        try {
            & $tarExe -xzf "..\$assetName" $BinaryName
            if ($LASTEXITCODE -ne 0) {
                Fail "failed to extract $BinaryName from $assetName (tar exit $LASTEXITCODE)"
            }
        } finally {
            Pop-Location
        }

        $extractedBin = Join-Path $extractDir $BinaryName
        if (-not (Test-Path -LiteralPath $extractedBin -PathType Leaf)) {
            Fail "extracted $BinaryName is missing"
        }
        $extractedItem = Get-Item -LiteralPath $extractedBin
        if (($extractedItem.Attributes -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) {
            Fail "extracted $BinaryName is not a regular file"
        }

        New-Item -ItemType Directory -Force -Path $installDir | Out-Null
        $stagedBin = Join-Path $installDir ('.hide.exe.tmp.' + [guid]::NewGuid().ToString('N'))
        Copy-Item -LiteralPath $extractedBin -Destination $stagedBin -Force
        Move-Item -LiteralPath $stagedBin -Destination $destBin -Force
        $stagedBin = $null

        Write-Output "Installed hide $manifestVersion to $destBin"
        if (-not (Test-DirInPath $installDir)) {
            Print-PathHint $installDir $destBin
        }
    } finally {
        if ($stagedBin -and (Test-Path -LiteralPath $stagedBin)) {
            Remove-Item -LiteralPath $stagedBin -Force -ErrorAction SilentlyContinue
        }
        if ($workDir -and (Test-Path -LiteralPath $workDir)) {
            Remove-Item -LiteralPath $workDir -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
}
