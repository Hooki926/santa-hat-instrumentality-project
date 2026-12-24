[CmdletBinding(DefaultParameterSetName='Preview')]
param(
    [Parameter(Mandatory,ParameterSetName='TestUpload')][switch]$TestUpload,
    [Parameter(Mandatory,ParameterSetName='Setup')][switch]$Setup,
    [Parameter(Mandatory,ParameterSetName='Publish')][switch]$Publish,
    [Parameter(ParameterSetName='Publish')][string]$PublicOrigin,
    [Parameter(ParameterSetName='Preview')]
    [Parameter(ParameterSetName='Publish')][string[]]$Notes = @()
)
$ErrorActionPreference = 'Stop'
$configDir = Join-Path $env:LOCALAPPDATA 'ChristmasHatPublisher'
$configFile = Join-Path $configDir 'r2.xml'
if ($Setup) {
    $account = (Read-Host 'Cloudflare Account ID').Trim()
    $bucket = (Read-Host 'R2 bucket name').Trim()
    $base = (Read-Host 'Public HTTPS origin (e.g. https://r2.biexiaozhi.cn)').Trim().TrimEnd('/')
    $id = (Read-Host 'R2 Access Key ID').Trim()
    if ($account -notmatch '^[a-f0-9]{32}$' -or $bucket -cnotmatch '^[a-z0-9][a-z0-9-]{1,61}[a-z0-9]$' -or
        $base -notmatch '^https://[a-z0-9.-]+$' -or $id -notmatch '^[a-z0-9]+$') { throw 'Invalid R2 settings' }
    $secret = Read-Host 'R2 Secret Access Key' -AsSecureString
    if (!$secret.Length) { throw 'Empty secret' }
    New-Item -ItemType Directory -Force -Path $configDir | Out-Null
    [pscustomobject]@{Account=$account; Bucket=$bucket; Base=$base; Credential=[pscredential]::new($id,$secret)} |
        Export-Clixml -LiteralPath $configFile
    Write-Host "Saved Windows user configuration: $configFile"
    return
}

$cfg = $null
if ($Publish -or $TestUpload) {
    $localFile = Join-Path $configDir 'r2.local.json'
    if (Test-Path -LiteralPath $localFile) {
        try {
            $settings = Get-Content -LiteralPath $localFile -Raw -Encoding UTF8 | ConvertFrom-Json
        } catch { throw 'Cannot parse r2.local.json. Check JSON syntax.' }
        $origin = ([string]$settings.PublicOrigin).Trim().TrimEnd('/')
        if ($PublicOrigin) { $origin = $PublicOrigin.Trim().TrimEnd('/') }
        $invalid = @(
            if ($settings.AccountId -notmatch '^[a-f0-9]{32}$') { 'AccountId' }
            if ($settings.Bucket -cnotmatch '^[a-z0-9][a-z0-9-]{1,61}[a-z0-9]$') { 'Bucket' }
            if ($Publish -and $origin -notmatch '^https://[a-z0-9.-]+$') { 'PublicOrigin' }
            if ($settings.AccessKeyId -notmatch '^[a-z0-9]+$') { 'AccessKeyId' }
            if ($settings.SecretAccessKey -notmatch '^[a-z0-9]+$') { 'SecretAccessKey' }
        )
        if ($invalid.Count) { throw "Check these fields in r2.local.json: $($invalid -join ', ')" }
        $secret = ConvertTo-SecureString $settings.SecretAccessKey -AsPlainText -Force
        $cfg = [pscustomobject]@{
            Account=$settings.AccountId; Bucket=$settings.Bucket; Base=$origin
            Credential=[pscredential]::new($settings.AccessKeyId,$secret)
        }
        $settings = $null
    } elseif (!$TestUpload -and (Test-Path -LiteralPath $configFile)) {
        $cfg = Import-Clixml -LiteralPath $configFile
    } else { throw 'Missing local R2 configuration' }
}
if ($cfg) {
    $endpoint = "https://$($cfg.Account).r2.cloudflarestorage.com/$($cfg.Bucket)"
    $curl = Join-Path $env:SystemRoot 'System32\curl.exe'
    function Invoke-R2Request([string]$ObjectKey,[string[]]$Options) {
        $cred = $cfg.Credential
        $password = $cred.GetNetworkCredential().Password
        if ($password -notmatch '^[a-z0-9]+$' -or $cred.UserName -notmatch '^[a-z0-9]+$') { throw 'Invalid credentials' }
        $auth = 'user = "' + $cred.UserName + ':' + $password + '"'
        $code = $auth | & $curl -q --config - --aws-sigv4 'aws:amz:auto:s3' --silent --show-error --connect-timeout 15 --max-time 180 --write-out '%{http_code}' @Options "$endpoint/$ObjectKey"
        if ($LASTEXITCODE) { throw "Transfer failed for $ObjectKey" }
        return [int]$code
    }
    if ($TestUpload) {
        $nonce = [guid]::NewGuid().ToString('N')
        $key = "christmas-hat/tests/$nonce.txt"
        $temp = [IO.Path]::GetTempFileName()
        try {
            [IO.File]::WriteAllText($temp,$nonce)
            $hash = (Get-FileHash $temp).Hash.ToLowerInvariant()
            $put = Invoke-R2Request $key @('--upload-file',$temp,'-o','NUL','-H',"x-amz-content-sha256: $hash",'-H','If-None-Match: *','-H','Cache-Control: no-store')
            Write-Output "PUT HTTP $put"
            if ($put -ne 200) { throw 'Test upload failed' }
            try {
                [IO.File]::WriteAllText($temp,'')
                $get = Invoke-R2Request $key @('-o',$temp)
                Write-Output "GET HTTP $get"
                if ($get -ne 200 -or (Get-FileHash $temp).Hash -ne $hash) { throw 'Verification failed' }
                Write-Output 'SHA256 matched'
            } finally {
                $del = Invoke-R2Request $key @('-X','DELETE','-o','NUL')
                Write-Output "DELETE HTTP $del"
                if ($del -notin 200,204) { throw "Cleanup failed: $key" }
            }
        } finally { Remove-Item -LiteralPath $temp }
        return
    }
}
$base = if ($PublicOrigin) { $PublicOrigin.Trim().TrimEnd('/') } elseif ($cfg) { $cfg.Base } else { 'https://r2.biexiaozhi.cn' }
if ($Publish -and $base -cne 'https://r2.biexiaozhi.cn') {
    throw 'PublicOrigin must match the client: https://r2.biexiaozhi.cn'
}
Push-Location $PSScriptRoot
try {
    $metadata = cargo metadata --format-version 1 --no-deps --offline | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'cargo metadata failed' }
    $version = ($metadata.packages | Where-Object name -eq 'christmas_hat').version
    if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Expected a stable Cargo version' }
    cargo build --release --locked --bin christmas_hat
    if ($LASTEXITCODE) { throw 'Build failed' }
    $exe = Join-Path $metadata.target_directory 'release\christmas_hat.exe'
    $manifest = Join-Path $metadata.target_directory 'latest.json'
    $key = "christmas-hat/releases/$version/christmas_hat.exe"
    $hash = (Get-FileHash $exe -Algorithm SHA256).Hash.ToLowerInvariant()
    $keyHandle = [Security.Cryptography.CngKey]::Open('ChristmasHat.Release.RSA3072')
    $rsa = [Security.Cryptography.RSACng]::new($keyHandle)
    try {
        $expected = [IO.File]::ReadAllBytes((Join-Path $PSScriptRoot 'src/update.modulus'))
        if ([Convert]::ToBase64String($expected) -cne [Convert]::ToBase64String($rsa.ExportParameters($false).Modulus)) {
            throw 'Release key mismatch'
        }
        $payload = @('christmas-hat', $version, (Get-Item $exe).Length, $hash, ($Notes -join "`n")) -join "`n"
        $sig = $rsa.SignData([Text.Encoding]::UTF8.GetBytes($payload), [Security.Cryptography.HashAlgorithmName]::SHA256, [Security.Cryptography.RSASignaturePadding]::Pkcs1)
        $signature = [BitConverter]::ToString($sig).Replace('-','').ToLowerInvariant()
    } finally { $rsa.Dispose(); $keyHandle.Dispose() }
    $json = [ordered]@{
        version=$version; published_at=[datetime]::UtcNow.ToString('o'); changelog=$Notes
        url="$base/$key"; size=(Get-Item $exe).Length; sha256=$hash; signature=$signature
    } | ConvertTo-Json
    [IO.File]::WriteAllText($manifest,$json,[Text.UTF8Encoding]::new($false))
    Write-Output $json
    if (!$Publish) { Write-Host "Preview only: $manifest"; return }

    $status = Invoke-R2Request $key @('--upload-file',$exe,'-o','NUL','-H',"x-amz-content-sha256: $hash",'-H','If-None-Match: *','-H','Content-Type: application/octet-stream','-H','Cache-Control: public, max-age=31536000, immutable')
    if ($status -notin 200,412) { throw "EXE upload failed: HTTP $status" }
    # A failed publication can be resumed only with an identical binary.
    $check = [IO.Path]::GetTempFileName()
    try {
        $status = Invoke-R2Request $key @('-o',$check)
        if ($status -ne 200 -or (Get-FileHash $check).Hash -ne $hash) { throw 'Remote EXE mismatch or download failed. Check the version before retrying.' }
        $publicStatus = & $curl -q -sS --max-time 90 -o $check -w '%{http_code}' "$base/$key"
        if ($LASTEXITCODE -or $publicStatus -ne '200' -or (Get-FileHash $check).Hash -ne $hash) {
            throw "Public download verification failed (HTTP $publicStatus). Manifest unchanged."
        }
        Write-Host 'Public EXE SHA256 matched'
    } finally { Remove-Item -LiteralPath $check }
    $digest = (Get-FileHash $manifest).Hash.ToLowerInvariant()
    $status = Invoke-R2Request 'christmas-hat/latest.json' @('--upload-file',$manifest,'-o','NUL','-H',"x-amz-content-sha256: $digest",'-H','Content-Type: application/json','-H','Cache-Control: no-cache')
    if ($status -ne 200) { throw "Manifest upload failed: HTTP $status" }
    Write-Host "Published $base/christmas-hat/latest.json"
} finally { Pop-Location }

