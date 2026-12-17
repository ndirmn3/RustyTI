# Regenerates assets/tokens.tsv from the TI-Toolkit token sheet shipped in tivars_lib_cpp (MIT).
#   .\scripts\gen-tokens.ps1 path\to\ti-toolkit-8x-tokens.xml
# Each line: token bytes (hex) <TAB> display text <TAB> other accepted spellings (TAB-separated).
param([Parameter(Mandatory)] [string]$Xml)
$ErrorActionPreference = "Stop"
[xml]$x = Get-Content $Xml -Encoding UTF8
$esc = { param($s) $s.Replace("\", "\\").Replace("`n", "\n").Replace("`t", "\t") }
$lines = foreach ($node in $x.tokens.ChildNodes) {
    $pairs = [Collections.Generic.List[object]]::new()
    if ($node.Name -eq "two-byte") { foreach ($t in $node.token) { $pairs.Add(@(($node.value + $t.value).Replace("$", ""), $t)) } }
    else { $pairs.Add(@($node.value.Replace("$", ""), $node)) }
    foreach ($p in $pairs) {
        $lang = @($p[1].version)[-1].lang | Where-Object code -eq "en" | Select-Object -First 1
        if (-not $lang -or $lang.display -eq "") { continue }
        $alts = @($lang.accessible) + @($lang.variant) | Where-Object { $_ -and $_ -ne $lang.display } | Select-Object -Unique
        (@($p[0], (& $esc $lang.display)) + ($alts | ForEach-Object { & $esc $_ })) -join "`t"
    }
}
[IO.File]::WriteAllLines((Join-Path $PSScriptRoot "..\assets\tokens.tsv"), $lines, [Text.UTF8Encoding]::new($false))
"$($lines.Count) tokens written"
