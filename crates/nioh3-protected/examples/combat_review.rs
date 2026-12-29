//! Private, read-only bridge between the shipped snapshot reader and the offline lab.
use nioh3_domain::loadout::{Bank, Role, BUILD_30101};
use nioh3_pc30001::{equipment_rules::melee_family_index, Resources};
use nioh3_save::{loadout::tag_ranges, sha256_hex, DecryptedSave};
use serde_json::json;
use std::{collections::BTreeMap, fmt::Write, fs, path::Path};

fn hex(b: &[u8]) -> String {
    b.iter()
        .fold(String::with_capacity(2 * b.len()), |mut s, x| {
            let _ = write!(s, "{x:02x}");
            s
        })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().collect();
    if !(4..=5).contains(&args.len()) {
        return Err("expected save copy, game executable and private output".into());
    }
    let exe = Path::new(&args[2]);
    if !sha256_hex(&fs::read(exe)?)
        .eq_ignore_ascii_case("0C72E515813D2DA37F52497D124803A3172E9D3B2829075795505C81C40A5F06")
    {
        return Err("unsupported executable".into());
    }
    let bytes = fs::read(&args[1])?;
    let save = DecryptedSave::from_container(&bytes)?;
    let plain = save.as_bytes();
    let revision = u32::from_le_bytes(plain[8..12].try_into()?);
    eprintln!("revision={revision:08x}");
    if revision != nioh3_save::user_layout::PC30101_REVISION {
        return Err("unsupported save revision".into());
    }
    nioh3_save::codec::verify_user_checksum(plain).map_err(|_| "invalid checksum")?;
    let s = nioh3_save::loadout::inspect(plain, nioh3_domain::loadout::SourceSelection::Active)
        .map_err(|_| "invalid inventory")?;
    if s.active.incomplete || !s.coverage.active_links_verified() {
        return Err("incomplete inventory or ambiguous equipment".into());
    }
    let r = Resources::load(exe)?;
    let a = &s.active;
    let mut rows = Vec::new();
    let mut index = BTreeMap::new();
    let mut counts = [0usize; 3];
    for row in &s.inventory {
        let scroll = match row.bank {
            Bank::Storage => {
                counts[2] += 1;
                continue;
            }
            Bank::Held => {
                counts[0] += 1;
                false
            }
            Bank::ScrollMain => {
                counts[1] += 1;
                true
            }
        };
        let p = &row.payload;
        let serial = p.identity().0;
        if p.key() == 0 || !s.owns_unique_identity(serial) {
            continue;
        }
        let positions: Vec<_> = (0..30)
            .filter(|&i| {
                scroll == matches!(i, 10 | 21)
                    && p.preset_eligible(Role::at(i))
                    && r.item_fits_slot_and_style(p.id(), i)
            })
            .collect();
        if positions.is_empty() {
            continue;
        }
        let family = r.item(p.id()).ok().and_then(melee_family_index);
        index.insert(serial, rows.len());
        rows.push(json!({"bank":if scroll{"scroll"}else{"held"},"index":row.index,"id":p.id(),"raw":hex(&p.0),"family":family,"slots":positions}));
    }
    let mut active = [None; 30];
    for (pos, opt) in a.positions.iter().enumerate() {
        if let Some(p) = opt {
            let i = *index
                .get(&p.identity().0)
                .ok_or_else(|| format!("missing active {pos}"))?;
            if rows[i]["raw"] != hex(&p.0) || !r.item_fits_slot_and_style(p.id(), pos) {
                return Err(format!("inconsistent position {pos}").into());
            }
            active[pos] = Some(i);
        }
    }
    if let Some(path) = args.get(4) {
        use nioh3_save::loadout::{
            prepare_reviewed_loadout_equip, EquipScope, LocalBank, ResolvedLocalRef,
            VerifiedEquipTables,
        };
        let targets: Vec<[Option<usize>; 30]> = serde_json::from_slice(&fs::read(path)?)?;
        let gear = VerifiedEquipTables::from_installed_rows(
            r.item.rows(),
            r.stone_table_130.rows(),
            r.skill_commands.rows(),
        )
        .map_err(|e| format!("{e:?}"))?;
        let all = r.hell_skill_binding_map();
        let mut results = Vec::new();
        for refs in targets {
            let changed_samurai = refs[..11] != active[..11];
            let changed_ninja = refs[11..22] != active[11..22];
            if (changed_samurai && changed_ninja) || refs[24..] != active[24..] {
                return Err("modified frozen position or unresolved backpointer".into());
            }
            let mut positions: [Option<ResolvedLocalRef>; 30] = Default::default();
            let mut bindings = BTreeMap::new();
            for (pos, entry) in refs.iter().enumerate() {
                let Some(i) = entry else { continue };
                let value = rows.get(*i).ok_or("unknown index")?;
                let bank = if value["bank"] == "scroll" {
                    Bank::ScrollMain
                } else {
                    Bank::Held
                };
                let slot_index = value["index"].as_u64().ok_or("bad slot")? as usize;
                let local = s
                    .inventory
                    .iter()
                    .find(|z| z.bank == bank && z.index == slot_index)
                    .ok_or("unresolved")?;
                let p = &local.payload;
                if !p.preset_eligible(Role::at(pos)) || !r.item_fits_slot_and_style(p.id(), pos) {
                    return Err("slot conflict".into());
                }
                if matches!(pos, 0 | 1 | 11 | 12) && p.is_hell() {
                    let sk = p.hell_skill();
                    if sk != 0 && !a.config.skills.iter().any(|x| x[0] == sk) {
                        bindings.insert(sk, all.get(&sk).ok_or("unresolved binding")?.clone());
                    }
                }
                let raw = if bank == Bank::Held {
                    nioh3_save::equipment_record(plain, slot_index)?
                } else {
                    save.raw_record(slot_index)?
                };
                positions[pos] = Some(ResolvedLocalRef {
                    bank: LocalBank::from_bank(bank),
                    slot_index,
                    item_id: p.id(),
                    inventory_key: p.key(),
                    identity64: p.identity().0,
                    expected_record_sha256: sha256_hex(raw),
                });
            }
            let digest = sha256_hex(&serde_json::to_vec(&(sha256_hex(&bytes), refs))?);
            let outcome = prepare_reviewed_loadout_equip(
                plain,
                &positions,
                bindings,
                &gear,
                EquipScope::EquipmentScrollsAndCores,
                r.verified_core_tables(),
                digest,
            );
            let row = match outcome {
                Ok((_, preview)) => {
                    json!({"refs":refs,"accepted":true,"gear":preview.equipment_changed,"scroll":preview.scrolls_changed,"cores":preview.soul_cores_changed})
                }
                Err(e) => json!({"refs":refs,"accepted":false,"reason":format!("{e:?}")}),
            };
            eprintln!("{row}");
            results.push(row);
        }
        serde_json::to_writer(
            fs::File::create_new(&args[3])?,
            &json!({"digest":sha256_hex(&bytes),"results":results}),
        )?;
        return Ok(());
    }
    let mut presets = Vec::new();
    for (num, h) in s.headers.iter().enumerate().filter(|(_, h)| h.occupied) {
        let Some(idx) = nioh3_domain::loadout::PresetIndex::new(num as u8) else {
            continue;
        };
        let Ok(view) = nioh3_save::loadout::inspect(
            plain,
            nioh3_domain::loadout::SourceSelection::Preset(idx),
        ) else {
            continue;
        };
        if let Some(d) = view.selected {
            let mut missing = Vec::new();
            let refs: Vec<_> = d
                .positions
                .iter()
                .enumerate()
                .map(|(pos, opt)| {
                    opt.as_ref().and_then(|p| {
                        let i = index.get(&p.identity().0).copied().filter(|&j| {
                            rows[j]["id"] == p.id() && r.item_fits_slot_and_style(p.id(), pos)
                        });
                        if i.is_none() {
                            missing.push(pos);
                        }
                        i
                    })
                })
                .collect();

            let archive: Vec<_> = d
                .positions
                .iter()
                .map(|slot| slot.as_ref().map(|p| hex(&p.0)))
                .collect();
            presets.push(json!({"archive":archive,"stats":d.attributes,"guardians":d.guardians,"number":num+1,"gear":refs,"missing":missing,"level":h.level,"incomplete":d.incomplete}));
        }
    }
    let ranges = tag_ranges(plain).map_err(|e| format!("{e:?}"))?;
    let mut fields = BTreeMap::new();
    for key in [
        0x618d6712, 0x2441b18a, 0xa6c2d359, 0x29c05501, 0xf454d443, 0xd21f2944, 0x5a3aadf8,
        0xcadd9d3b,
    ] {
        fields.insert(
            format!("{key:08x}"),
            hex(&plain[ranges
                .get(&key)
                .ok_or_else(|| format!("missing {key:08x}"))?
                .clone()]),
        );
    }
    eprintln!(
        "level={} style={} records={counts:?} admitted={} positions={active:?}",
        a.level,
        s.current_style,
        rows.len()
    );
    let value = json!({"presets":presets,"revision":revision,"build":BUILD_30101,"digest":sha256_hex(&bytes),"level":a.level,"stats":a.attributes,"guardians":a.guardians,"style":s.current_style,"active":active,"counts":counts,"rows":rows,"skills":a.config.skills,"prestige":a.config.prestige,"fields":fields});
    let output = fs::File::create_new(&args[3])?;
    serde_json::to_writer(output, &value)?;
    Ok(())
}
