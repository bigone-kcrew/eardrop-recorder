# Test-only NTFS inheritance probe. No credentials or raw CLI output are printed.
param([Parameter(Mandatory=$true)][string]$Exe)
$ErrorActionPreference = 'Stop'
$base = Join-Path ([IO.Path]::GetTempPath()) ("eardrop-acl-test-" + [guid]::NewGuid().ToString("N"))
$identity = [Security.Principal.WindowsIdentity]::GetCurrent().User
$system = [Security.Principal.SecurityIdentifier]::new("S-1-5-18")
$users = [Security.Principal.SecurityIdentifier]::new("S-1-5-32-545")
$inherit = [Security.AccessControl.InheritanceFlags]'ContainerInherit,ObjectInherit'
$allow = [Security.AccessControl.AccessControlType]::Allow
New-Item -ItemType Directory -Path $base | Out-Null
try {
    foreach ($shared in $false,$true) {
        $parent = Join-Path $base ("parent-" + $shared)
        New-Item -ItemType Directory -Path $parent | Out-Null
        $acl = Get-Acl -LiteralPath $parent
        $acl.SetAccessRuleProtection($true, $false)
        foreach ($old in @($acl.Access)) { [void]$acl.RemoveAccessRuleSpecific($old) }
        foreach ($sid in $identity,$system) {
            $acl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new($sid,'FullControl',$inherit,'None',$allow))
        }
        # Parent contains generated test fixtures only.
        if ($shared) { $acl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new($users,'ReadAndExecute',$inherit,'None',$allow)) }
        Set-Acl -LiteralPath $parent -AclObject $acl
        $store = Join-Path $parent "store"
        & $Exe init $store 127.0.0.1 | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "fixture initialization failed" }
        $pair = Join-Path $store "pair-fixture.json"
        & $Exe pair $store $pair | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "fixture pairing failed" }
        $rootAcl = Get-Acl -LiteralPath $store
        if (-not $rootAcl.AreAccessRulesProtected) { throw "new store inherited parent permissions" }
        foreach ($file in @($store,$pair,(Join-Path $store "identity.json"))) {
            $readers = (Get-Acl -LiteralPath $file).GetAccessRules($true,$true,[Security.Principal.SecurityIdentifier]) |
                Where-Object { $_.IdentityReference -eq $users -and $_.AccessControlType -eq $allow -and ($_.FileSystemRights -band [Security.AccessControl.FileSystemRights]::ReadData) -ne 0 }
            if (@($readers).Count -ne 0) { throw "broad read grant on synthetic secret" }
        }

        # Deliberately broaden a disposable fixture only. The application must refuse
        # both new export and launch, without repairing any existing ACL or contents.
        $oldRegistry = (Get-FileHash -LiteralPath (Join-Path $store "pairs.json")).Hash
        $tampered = Get-Acl -LiteralPath $pair
        $tampered.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new($users,'Read',$allow))
        Set-Acl -LiteralPath $pair -AclObject $tampered
        $sddlBefore = (Get-Acl -LiteralPath $pair).Sddl
        $other = Join-Path $store "pair-second.json"
        & $Exe pair $store $other 2>$null | Out-Null
        if ($LASTEXITCODE -eq 0 -or (Test-Path -LiteralPath $other)) { throw "broad file ACL accepted" }
        "" | & $Exe listen $store 127.0.0.1:0 2>$null | Out-Null
        if ($LASTEXITCODE -eq 0) { throw "listener accepted broad file ACL" }
        if ((Get-Acl -LiteralPath $pair).Sddl -ne $sddlBefore) { throw "CLI changed existing ACL" }
        if ((Get-FileHash -LiteralPath (Join-Path $store "pairs.json")).Hash -ne $oldRegistry) { throw "CLI changed paired devices" }
        Write-Host ("Verified protected synthetic store and fail-closed reopening, shared parent = " + $shared)
    }
} finally {
    Remove-Item -LiteralPath $base -Recurse -Force
}
# The last native call intentionally returned failure. Do not forward it after all assertions passed.
exit 0
