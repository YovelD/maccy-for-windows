# Windows PowerShell 5.1. Called only by the explicit Rust storage benchmark.
param(
    [Parameter(Mandatory)][string]$Directory,
    [Parameter(Mandatory)][int]$Samples
)
$ErrorActionPreference = 'Stop'
$directoryInfo = Get-Item -LiteralPath $Directory
if ($directoryInfo.Name -notmatch '^Maccy-storage-test-[a-f0-9-]{36}$' -or
    $directoryInfo.Parent.FullName -ne [IO.Path]::GetTempPath().TrimEnd('\')) {
    throw 'Only temporary benchmark profiles are allowed.'
}
$assembly = [Reflection.Assembly]::LoadFrom((Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../../../Maccy/bin/Release/net481/Maccy.exe')).Path)
$historyType = $assembly.GetType("Maccy.Windows.History", $true)
$state = $historyType.GetMethod("ReadIndex", [Reflection.BindingFlags]"NonPublic,Static").Invoke($null, @($Directory))
$source = 'Maccy synthetic storage benchmark'
if ($state.Items.Count -ne 1000 -or $state.Items[0].Source -ne $source) {
    throw 'Fixture mismatch'
}

# Bind the actual constructor and methods once. Neither reflection lookup
# nor process startup is included in individual operation timings.
$history = [Activator]::CreateInstance($historyType, @($Directory))
$first = $history.Items[0]
$clip = $history.Load($first)
$expr = [Linq.Expressions.Expression]
$instance = $expr::Constant($history)
$ctor = $historyType.GetConstructor([Type[]]@([string]))
$newExpression = $expr.GetMethod('New', [Type[]]@([Reflection.ConstructorInfo], [Linq.Expressions.Expression[]]))
$open = $newExpression.Invoke($null, @($ctor, [Linq.Expressions.Expression[]]@($expr::Constant($Directory))))
$load = $expr::Call($instance, $historyType.GetMethod('Load'), [Linq.Expressions.Expression[]]@($expr::Constant($first)))
$add = $expr::Call($instance, $historyType.GetMethod('Add'), [Linq.Expressions.Expression[]]@(
    $expr::Constant($clip), $expr::Constant($source), $expr::Constant('')))

function Measure-Operation([string]$Label, [Linq.Expressions.Expression]$Call) {
    $action = $expr::Lambda([Action], $Call, [Linq.Expressions.ParameterExpression[]]@()).Compile()
    1..3 | ForEach-Object { $action.Invoke() }
    $timer = [Diagnostics.Stopwatch]::new()
    $times = for ($i = 0; $i -lt $Samples; $i++) {
        $timer.Restart()
        $action.Invoke()
        $timer.Stop()
        $timer.Elapsed.TotalMilliseconds
    }
    [array]::Sort($times)
    Write-Output ("C#   {0,-10} p50 {1,8:N3} ms   p95 {2,8:N3} ms" -f $Label, $times[[math]::Floor($Samples/2)], $times[[math]::Ceiling(0.95*$Samples)-1])
}

Measure-Operation 'open' $open
Measure-Operation 'load' $load
Measure-Operation 'duplicate' $add
if ($history.Items.Count -ne 1000 -or $history.Items[0].Copies -ne (1 + 3 + $Samples)) {
    throw 'The benchmark did not update the expected entry.'
}
