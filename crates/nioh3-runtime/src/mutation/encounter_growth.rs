//! PC 3.1.1.0 enemy growth. Only nested HP, weapon attack and defense
//! calculations for an actor created by our current scroll can use full rank.
//! All calls keep the native table lookup, interpolation and extrapolation.
use super::super::CodeBuilder;
use super::{active_manager, actors, invalid, require_enabled, Encounter, RuntimeError, PARAMS};

pub(crate) const GROWTH_SITE: u64 = 0x315CB1;
pub(crate) const GROWTH_LOAD: [u8; 5] = [0x8b, 0xce, 0x41, 0x8b, 0xf8];

// 315C90 is shared. Before touching any combatant, require the exact column
// and all three return addresses, from the innermost frame to 315898. At
// this site the saves of RSI, RDI, R14 account for 18h. Each intervening
// frame contributes 30h, including its return address and shadow space.
fn callers(b: &mut CodeBuilder, base: u64) -> Result<(), RuntimeError> {
    for (column, path) in [
        (2u8, [0x314310u64, 0x69a362, 0x315930]),
        (3, [0x315c64, 0x315c2e, 0x315981]),
        (4, [0x314360, 0x3142da, 0x3159b9]),
    ] {
        let next = format!("column_{column}");
        b.emit(&[0x48, 0x83, 0xfa, column]);
        b.branch(&[0x0f, 0x85], &next);
        for (off, return_pc) in [0x18, 0x48, 0x78].into_iter().zip(path) {
            b.emit(&[0x49, 0xbb]);
            b.emit(&(base + return_pc).to_le_bytes());
            b.emit(&[0x4c, 0x39, 0x5c, 0x24, off]);
            b.branch(&[0x0f, 0x85], "resume");
        }
        b.branch(&[0xe9], "matched_path");
        b.mark(&next)?;
    }
    b.branch(&[0xe9], "resume");
    b.mark("matched_path")
}

pub(crate) fn growth(plan: &Encounter, base: u64, binding: u64) -> Result<Vec<u8>, RuntimeError> {
    plan.validate()?;
    if !plan.full_growth() {
        return Err(invalid());
    }
    let mut b = CodeBuilder::new();
    // RDI, RBX and R11 have already been saved or die at 315CB1..315CC1.
    // Keep RAX (pointer to the native saved input), R9, R10 and the stack.
    b.emit(&[0x48, 0x89, 0xc7]); // mov rdi,rax
    b.emit(&[0x41, 0x81, 0xfc, 0xff, 0xff, 0, 0]); // cmp r12d,65535
    b.branch(&[0x0f, 0x86], "resume");
    require_enabled(&mut b, binding, "resume")?;
    callers(&mut b, base)?;
    b.emit(&[0x41, 0x0f, 0xb7, 0xc4, 0x41, 0x39, 0xc0]); // r8d = low word of r12d?
    b.branch(&[0x0f, 0x85], "resume");

    // Require the verified parameter holder, stride and table header (ordinal 294).
    b.emit(&[0x48, 0xa1]);
    b.emit(&(base + PARAMS).to_le_bytes());
    b.emit(&[0x48, 0x85, 0xc0]);
    b.branch(&[0x0f, 0x84], "resume");
    b.emit(&[0x48, 0x39, 0x88, 0x98, 0x02, 0, 0]);
    b.branch(&[0x0f, 0x85], "resume");
    b.emit(&[0x83, 0xfe, 16]);
    b.branch(&[0x0f, 0x85], "resume");
    b.emit(&[0x48, 0xb8, 0x00, 0x22, 0x04, 0x20, 0xce, 0x0d, 0, 0]);
    b.emit(&[0x49, 0x39, 0x02]); // cmp [r10],rax
    b.branch(&[0x0f, 0x85], "resume");

    active_manager(&mut b, plan, base);
    b.emit(&[0x81, 0xb8, 0x24, 0x2c, 0, 0]);
    b.emit(&plan.seed.to_le_bytes());
    b.branch(&[0x0f, 0x85], "resume");
    b.emit(&[0x49, 0xbb]);
    b.emit(&binding.to_le_bytes());
    b.emit(&[0x4d, 0x8b, 0x1b, 0x4d, 0x85, 0xdb]);
    b.branch(&[0x0f, 0x84], "resume");
    b.emit(&[0x4c, 0x39, 0x98, 0xf0, 0x2b, 0, 0]);
    b.branch(&[0x0f, 0x85], "resume");

    // 315898 keeps the stats owner in R14 and full input in R12D.
    b.emit(&[0x4d, 0x85, 0xf6]);
    b.branch(&[0x0f, 0x84], "resume");
    b.emit(&[0x45, 0x39, 0x66, 0x34]); // [r14+34h] == r12d
    b.branch(&[0x0f, 0x85], "resume");
    b.emit(&[0x4d, 0x8b, 0x1e, 0x4d, 0x85, 0xdb]); // r11 = [r14]
    b.branch(&[0x0f, 0x84], "resume");
    b.emit(&[0x48, 0xbb]);
    b.emit(&actors(binding)?.to_le_bytes());
    for (i, enemy) in plan.occupants().enumerate() {
        let Some(raw) = enemy.combat_rank.filter(|&v| v > u32::from(u16::MAX)) else {
            continue;
        };
        let next = format!("slot_{i}");
        b.emit(&[0x41, 0x81, 0xfc]);
        b.emit(&raw.to_le_bytes());
        b.branch(&[0x0f, 0x85], &next);
        b.emit(&[0x4c, 0x39, 0x9b]);
        b.emit(&((i * 8) as u32).to_le_bytes()); // compare with our own pointer, never dereference a saved pointer
        b.branch(&[0x0f, 0x85], &next);
        b.emit(&[0x4d, 0x39, 0xb3, 0xa0, 3, 0, 0]); // [actor + 3a0h] == stats
        b.branch(&[0x0f, 0x85], "resume");
        b.emit(&[0x41, 0x8b, 0x03, 0xc1, 0xe8, 4, 0x3d]);
        b.emit(&enemy.key.to_le_bytes());
        b.branch(&[0x0f, 0x85], &next);
        b.emit(&[0x45, 0x89, 0xe0]); // mov r8d,r12d
        b.branch(&[0xe9], "resume");
        b.mark(&next)?;
    }
    b.mark("resume")?;
    b.emit(&[0x48, 0x89, 0xf8]); // mov rax,rdi

    // Full rank always exceeds the last index. 315CF1 takes 1AEA8E2,
    // which extrapolates using EDI, leaving the original stack slot intact.
    b.emit(&GROWTH_LOAD);
    b.emit(&[0xff, 0x25, 0, 0, 0, 0]);
    b.emit(&(base + GROWTH_SITE + GROWTH_LOAD.len() as u64).to_le_bytes());
    b.finish()
}
