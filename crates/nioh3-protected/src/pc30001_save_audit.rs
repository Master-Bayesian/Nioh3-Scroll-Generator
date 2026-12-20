//! Opt-in aggregate audit of the supplied PC3 plaintext snapshots.
use super::{word, Equipment};
use std::path::Path;

#[test]
fn read_only_pc3_save_audit() -> Result<(), String> {
    let Some(dir) = std::env::var_os("NIOH3_PC3_AUDIT_DIR") else {
        return Ok(());
    };
    let exe = crate::pc30001_test_input::game().ok_or("installed PC3 game required")?;
    let equipment = Box::leak(Box::new(Equipment::load(&exe)?));
    let cases = super::lifecycle_tests::load_cases()?.unwrap_or_default();
    let mut witnessed = vec![false; cases.len()];
    for name in ["set1_SAVEDATA.dec", "set2_SAVEDATA.dec"] {
        let file = Path::new(&dir).join(name);
        let save = std::fs::read(&file).map_err(|err| err.to_string())?;
        for (container, offset, stride, slots, tag) in [
            ("Bag", 0x270306, 0xF0, 2500, 0x938A61DDu32),
            ("Storehouse", 0x18D9FA, 0xE8, 4000, 0xFE422A50),
        ] {
            let framed = save
                .get(offset - 12..offset + stride * slots)
                .ok_or("truncated equipment array")?;
            assert_eq!(super::long(framed, 0), tag);
            assert_eq!(super::long(framed, 8) as usize, stride * slots);
            let mut counts = [0; 3];
            for record in framed[12..].chunks_exact(stride) {
                if word(record, 0) == 0 {
                    continue;
                }
                for (index, fixture) in cases.iter().enumerate() {
                    if !witnessed[index]
                        && fixture.len() == record.len()
                        && fixture[..0x1C] == record[..0x1C]
                        && fixture[0x28..] == record[0x28..]
                    {
                        witnessed[index] = true;
                    }
                }
                match equipment.audit(record, false)["verdict"].as_str() {
                    Some("natural") => counts[0] += 1,
                    Some("unverified") => counts[1] += 1,
                    Some("unnatural") => counts[2] += 1,
                    other => return Err(format!("unexpected verdict: {other:?}")),
                }
            }
            println!("{name} {container}, natural/unverified/unnatural: {counts:?}");
        }
        assert_eq!(save, std::fs::read(file).map_err(|err| err.to_string())?);
    }
    if !cases.is_empty() {
        let missing: Vec<_> = witnessed
            .iter()
            .enumerate()
            .filter_map(|(index, hit)| (!hit).then_some(index + 1))
            .collect();
        assert_eq!(missing, [43], "043 is the companion-only snapshot row");
        println!("Appendix C: 89 matching masked records across the two snapshots");
    }
    Ok(())
}
