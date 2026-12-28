# Offline PC 3.01.01 research replay. Independent files and the ordered run log remain in the build root.
[CmdletBinding()]
param(
    [ValidateSet("All","foundation","inputs","packets","inventory","scenarios","ranking","effects","profile","coverage","index")]
    [string]$Stage = "All",
    [string]$From = "",
    [string]$Through = "",
    [switch]$ReuseGenerated,
    [switch]$ListSteps
)
$stages=[ordered]@{
    foundation = @(
        'lab'
        'pointer_check'
        'rea_index'
        'groups'
        'clans'
        'contrast'
        'clan_switch'
        'curves'
        'arts'
        'sets'
        'selection'
        'compatibility'
        'worn'
        'hit'
        'cores'
        'motion_source'
        'motion_native full'
        'collision'
        'motion_index'
        'motion_delta'
        'status_domain'
        'status_pairs full'
        'medicine'
        'status_timeline'
        'status_factory'
        'progress_bonus'
    )
    inputs = @(
        'panel'
        'attributes'
        'weapon_pass'
        'guardians'
        'equipment'
        'stat_builder'
        'actor_slots'
        'allocation'
        'stat_effects'
        'enhancement'
        'attack_packet'
        'agility'
        'passive_skills'
        'mystic'
        'skill_books'
        'reward_slots full'
        'volumes'
        'encounters'
        'enemy_builder'
        'encounter_levels'
        'level_context'
        'level_breaks'
        'population'
        'site_profiles'
        'vitals'
        'resource_spend'
        'periodic'
        'tick_sources'
        'resistance_setup'
        'status_atlas'
        'tick_spend'
    )
    packets = @(
        'familiar_status'
        'projectile_scripts'
        'shot_commands'
        'shot_program'
        'familiar_program'
        'core_keys'
        'familiar_trigger'
        'familiar_cast'
        'scenario_index'
        'ki_debit'
        'training_targets'
        'sustain_profile'
        'sustain_runs'
        'sustain_edges'
        'sustain_controls'
        'sustain_choices'
        'sustain_decisions'
        'sustain_requirements'
        'point_budget'
        'reset_points'
        'packet_filters'
        'attack_defense'
        'contact_chain'
        'targets'
        'unified'
        'player_packet'
        'spell_packet'
        'spell_order'
        'spell_swap'
        'shot_bridge'
        'received'
        'versatility'
    )
    inventory = @(
        'coexistence'
        'wear'
        'stock'
    )
    scenarios = @(
        'settlement'
        'scene_weapons'
        'arts_state'
        'arts_stats'
        'arts_contacts'
        'water_loadout'
        'scene_contact'
        'scene_direct'
        'ki_cost'
        'ki_cast'
        'ki_routes'
        'water_replay'
        'held_routes'
        'held_commit'
        'spirit_attack'
        'snapshot_wire'
        'snapshot_more'
        'snapshot_skills'
        'snapshot_selectors'
        'snapshot_budget'
        'skill_budget'
    )
    ranking = @(
        'stock_scores control'
        'stock_scores main'
        'ranking'
        'overall'
        'compare_stock'
        'extra_points'
        'endgame_points'
    )
    effects = @(
        'coating_contact'
        'coating'
        'event_sources'
        'event_gear'
        'critical_life'
        'gear_filters'
        'event_trigger'
        'change_consumption'
        'supply_counts'
        'spell_sets'
        'scene_shots'
        'peak_commands'
        'prepared_rebuild'
        'spell_catalog'
        'spell_return'
        'spell_gate'
        'held_scores'
        'spell_trigger'
        'ignition_set'
        'selector_controls'
        'combat_sets'
        'ailment_records'
        'target_bonus'
        'target_status'
        'combat_stacks'
        'stack_windows'
        'peer_states'
        'channel_contact'
        'ignition'
        'channel_cases'
        'ignition_chain'
        'reapply'
        'sf_capacity'
        'sf_source'
        'credit_gear'
        'empire'
        'credit_stacking'
        'credit_routes'
        'credit_controls'
        'channel_credit'
        'empire_charge'
        'confusion'
        'channel_batch'
        'channel_mix'
        'confusion_timers'
        'grace_routes'
        'grace_compare'
    )
    profile = @(
        'snapshot_region'
        'snapshot_area'
        'region_source'
        'area_source'
        'snapshot_world'
        'world_replay'
        'boon_source'
        'title_source'
        'title_budget'
        'session_source'
        'progress_replay'
    )
    coverage = @(
        'contacts full'
        'neutral'
        'full_rows full'
        'packet_rows full'
        'packet_links'
        'responses full'
        'responses full owned'
        'paths'
        'path_rows full'
    )
    index = @(
        'evidence'
    )
}
$sequence = foreach ($name in $stages.Keys) {
    if ($Stage -ne "All" -and $Stage -ne $name) { continue }
    if ($name -eq "foundation" -and $Stage -eq "All" -and !$ReuseGenerated) { "rust-generate" }
    $stages[$name]
    if ($name -eq "inventory") { "rust-owners" }
}
$sequence=@($sequence)
if ($ListSteps) { return $sequence }
. "$PSScriptRoot/Replay-Environment.ps1"
$first=if ($From) { [array]::IndexOf($sequence,$From) } else { 0 }
$last=if ($Through) { [array]::IndexOf($sequence,$Through) } else { $sequence.Count-1 }
if ($first -lt 0 -or $last -lt $first) { throw "Invalid replay selection" }
foreach($case in $sequence[$first..$last]) {
    $tokens = $case.Split(" ")
    $name = $tokens[0]
    $path=Join-Path $PSScriptRoot ($name+".py")
    $log=Join-Path "$Replay/logs" ($case.Replace(" ","-")+".log")
    $begin=[DateTime]::UtcNow
    $timer=[Diagnostics.Stopwatch]::StartNew()
    Write-Host "BEGIN $case"
    $code=1
    try {
        if ($case.StartsWith("rust-")) {
            $path=Join-Path $PSScriptRoot "Invoke-InventoryFixtures.ps1"
            & $path -Phase $case.Substring(5) *> $log
            $code=0
        } else {
            $parameters=@{Python=$PY; MinimumFreeGiB=0; ScriptPath=$path}
            if ($tokens.Count -gt 1) { $parameters.ScriptArgument = [string[]]$tokens[1..($tokens.Count-1)] }
            & $VerifiedLauncher @parameters *> $log
            $code=$LASTEXITCODE
        }
    } finally {
        $elapsed=[Math]::Round($timer.Elapsed.TotalSeconds,3)
        $rec=[ordered]@{
            step=$case
            utc=$begin.ToString("o")
            seconds=$elapsed
            exitCode=$code
            sourceSha256=(Get-FileHash -LiteralPath $path).Hash
        }
        if (Test-Path -LiteralPath $log) { $rec.logSha256=(Get-FileHash -LiteralPath $log).Hash }
        $rec | ConvertTo-Json -Compress | Add-Content -LiteralPath "$Replay/steps.jsonl" -Encoding utf8NoBOM
    }
    if ($code -ne 0) {
        Get-Content -LiteralPath $log -Tail 17
        throw "Replay step failed at $case"
    }
    Write-Host "PASS $case ($elapsed s)"
}
