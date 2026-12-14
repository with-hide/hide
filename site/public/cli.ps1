# Install only the `hide` CLI binary for this user from the latest stable
# with-hide/hide release's device bundle. Starts no app, daemon or service.
# Works in Windows PowerShell 5.1 and PowerShell 7+.
#
# Environment overrides (for tests and release candidates):
#   HIDE_CLI_DIR         destination folder (default: %LOCALAPPDATA%\hide\bin)
#   HIDE_CLI_VERSION     release version to install (e.g. 1.4.3 or v1.4.3)
#   HIDE_CLI_BUNDLE_DIR  local folder with device-bundles.json and the bundle archive
#   HIDE_CLI_BASE_URL    release host base URL (default: https://github.com/with-hide/hide)

& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'

    if ($PSVersionTable.PSEdition -ne 'Core') {
        [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    }

    $DefaultBaseUrl = 'https://github.com/with-hide/hide'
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

    function Download-File([string]$Url, [string]$DestPath, [bool]$AllowHttp) {
        if ($Url -match '^https://') {
            # ok
        } elseif ($AllowHttp -and $Url -match '^http://') {
            # allowed for explicit HIDE_CLI_BASE_URL overrides
        } else {
            Fail "refusing download URL: $Url"
        }
        try {
            Invoke-WebRequest -Uri $Url -OutFile $DestPath -UseBasicParsing -TimeoutSec 600
        } catch {
            Fail "download failed ($Url): $($_.Exception.Message)"
        }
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

    $workDir = $null
    $stagedBin = $null

    try {
        $platform = Detect-Platform
        $tarExe = Find-Tar

        $installDir = if ($env:HIDE_CLI_DIR) {
            $env:HIDE_CLI_DIR
        } else {
            if (-not $env:LOCALAPPDATA) {
                Fail 'LOCALAPPDATA is not set; set LOCALAPPDATA or HIDE_CLI_DIR'
            }
            Join-Path $env:LOCALAPPDATA 'hide\bin'
        }

        $reqVersion = $null
        if ($env:HIDE_CLI_VERSION) {
            $reqVersion = $env:HIDE_CLI_VERSION -replace '^v', ''
            Validate-Version $reqVersion $false
        }

        $bundleDir = $env:HIDE_CLI_BUNDLE_DIR
        $allowHttp = [bool]$env:HIDE_CLI_BASE_URL
        $baseUrl = if ($env:HIDE_CLI_BASE_URL) { $env:HIDE_CLI_BASE_URL.TrimEnd('/') } else { $DefaultBaseUrl }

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
                "$baseUrl/releases/download/v$reqVersion/$ManifestName"
            } else {
                "$baseUrl/releases/latest/download/$ManifestName"
            }
            Download-File $manifestUrl $manifestPath $allowHttp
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

        $expectedAsset = "hide-device-$platform-$manifestVersion.tar.gz"
        $assetName = [string]$platEntry.asset
        if ($assetName -ne $expectedAsset) {
            Fail "unexpected bundle filename in $ManifestName`: $assetName (expected $expectedAsset)"
        }

        $expectedArchiveSha = [string]$platEntry.sha256
        Assert-Sha256Hex $expectedArchiveSha 'archive sha256'

        $binProp = if ($platEntry.files) { $platEntry.files.PSObject.Properties[$BinaryName] } else { $null }
        if ($null -eq $binProp -or $null -eq $binProp.Value) {
            Fail "$BinaryName entry missing in $ManifestName for $platform"
        }
        $expectedBinSha = [string]$binProp.Value.sha256
        Assert-Sha256Hex $expectedBinSha "$BinaryName sha256"

        $archiveWorkPath = Join-Path $workDir $assetName
        if ($bundleDir) {
            $localArchive = Join-Path $bundleDir $assetName
            if (-not (Test-Path -LiteralPath $localArchive -PathType Leaf)) {
                Fail "bundle archive not found: $localArchive"
            }
            $archiveCheckPath = $localArchive
        } else {
            $archiveUrl = "$baseUrl/releases/download/v$manifestVersion/$assetName"
            Download-File $archiveUrl $archiveWorkPath $allowHttp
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

        $actualBinSha = Get-Sha256Hex $extractedBin
        if ($actualBinSha -ne $expectedBinSha) {
            Fail "checksum mismatch for extracted $BinaryName (expected $expectedBinSha, got $actualBinSha)"
        }

        New-Item -ItemType Directory -Force -Path $installDir | Out-Null
        $stagedBin = Join-Path $installDir ('.hide.exe.tmp.' + [guid]::NewGuid().ToString('N'))
        Copy-Item -LiteralPath $extractedBin -Destination $stagedBin -Force
        $destBin = Join-Path $installDir $BinaryName
        Move-Item -LiteralPath $stagedBin -Destination $destBin -Force
        $stagedBin = $null

        Write-Output "Installed hide $manifestVersion to $destBin"
        if (-not (Test-DirInPath $installDir)) {
            Write-Output ''
            Write-Output "$installDir is not on your PATH."
            Write-Output 'For this terminal:'
            Write-Output "  `$env:Path = `"$installDir;`$env:Path`""
            Write-Output 'To keep it in new terminals, add that folder to your user Path in "Edit environment variables for your account", or run:'
            Write-Output "  [Environment]::SetEnvironmentVariable('Path', `"$installDir;`" + [Environment]::GetEnvironmentVariable('Path', 'User'), 'User')"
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
