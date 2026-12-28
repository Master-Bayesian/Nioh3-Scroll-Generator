// Portable CUDA and shader-model-5 evaluator. All floating arithmetic that
// affects a decision goes through the binary32 helpers at this boundary.
#ifdef __CUDACC__
using uint = uint32_t;
#define P3_FN __device__
#define P3_REF(type, name) type& name
#define P3_LOOP
struct P3Plan { const uint* data; };
P3_FN uint p3Word(P3Plan plan, uint i) { return plan.data[i]; }
P3_FN float p3Float(uint bits) { return __uint_as_float(bits); }
P3_FN float p3Sub(float a, float b) { return __fsub_rn(a, b); }
P3_FN float p3Abs(float value) { return fabsf(value); }
P3_FN uint p3Index(uint word, uint n) {
    const float scale = __fmul_rn(__uint2float_rn(word), 0.0000152587890625f);
    return min(n - 1, __float2uint_rz(__fmul_rn(scale, __uint2float_rn(n))));
}
#else
#define P3_FN
#define P3_REF(type, name) inout type name
#define P3_LOOP [loop]
StructuredBuffer<uint> p3PlanWords : register(t4);
struct P3Plan { uint unused; };
uint p3Word(P3Plan plan, uint i) { return p3PlanWords[i]; }
float p3Float(uint bits) { return asfloat(bits); }
float p3Sub(float a, float b) { precise float r = a - b; return r; }
float p3Abs(float value) { return abs(value); }
uint p3Index(uint word, uint n) {
    precise float scale = float(word) * 0.0000152587890625f;
    precise float scaled = scale * float(n);
    return min(n - 1, uint(scaled));
}
#endif

static const uint P3_NONE = 0xffffffffu;
static const uint P3_NATURAL = 1u;
static const uint P3_CHEAP = 2u;
static const uint P3_EFFECT = 4u;
static const uint P3_ENEMY_RULE = 8u;
static const uint P3_OCCURRENCE = 16u;
static const uint P3_FAULT = 32u;
static const uint P3_MATCH = 31u;
static const uint P3_PIVOT_REJECT = 64u;
static const uint P3_TOTAL_AUXILIARY = 4u;
static const uint P3_R4_PRIMARY_PIVOT = 8u;
static const uint P3_FIRST_CLEAR_REVEAL = 16u;
static const uint P3_R5_REVISION = 32u;
static const uint P3_MASTERPIECE_CHECK = 64u;
static const uint P3_MASTERPIECE_UPGRADE = 128u;
#ifdef __CUDACC__
static __device__ __constant__ uint P3_STRIDE[21]
#else
static const uint P3_STRIDE[21]
#endif
 = {16,1,8,1,1,1,12,11,1,8,6,8,1,7,1,4,4,3,1,1,1};

P3_FN uint p3Count(P3Plan p, uint s) { return p3Word(p, 17 + 2*s); }
P3_FN uint p3Row(P3Plan p, uint s, uint i) { return p3Word(p, 16 + 2*s) + P3_STRIDE[s]*i; }
P3_FN uint p3At(P3Plan p, uint s, uint i, uint field) { return p3Word(p,p3Row(p,s,i)+field); }
P3_FN uint p3Cfg(P3Plan p, uint field) { return p3At(p,0,0,field); }
P3_FN uint p3Next(P3_REF(uint, rng)) { rng = rng*69069u+1u; return rng >> 16; }
P3_FN uint p3RuleTicket(P3_REF(uint, rng), uint rev, uint total) {
    uint first = p3Next(rng);
    if (rev == 1u) return p3Index(first,total);
    uint second = p3Next(rng);
    return ((first << 16) | second) % total;
}

struct P3Record {
    uint seed;
    uint offset;
    uint flags;
    uint mode;
    uint terrain;
};

P3_FN bool p3Natural(uint seed) { return seed <= 0x0fffffffu && (seed & 65535u) != 0; }
P3_FN uint p3Enumerate(P3Plan p, uint family, uint flat) {
    uint seed;
    if (p3Word(p,10) == 1u) {
        uint n = p3Count(p,1);
        uint low = flat/n;
        uint bucket = flat%n;
        uint high = p3At(p,1,(low%n + bucket)%n,0);
        seed = ((high << 16) | ((low*p3Word(p,11)) & 65535u));
        return (seed-1u)*0xa5e2a705u;
    }
    uint f = p3Row(p,2,family);
    seed = (p3At(p,1,p3Word(p,f)+(flat >> 16),0) << 16) | (flat & 65535u);
    uint pivot = p3Word(p,f+2), promotion = p3Word(p,f+3);
    uint promoted = 0;
    P3_LOOP for (uint draw=pivot; draw>0; --draw) {
        if (draw == promotion) promoted = seed >> 16;
        seed = (seed-1u)*0xa5e2a705u;
    }
    P3_LOOP for (uint i=0; i<p3Word(p,f+5); ++i) {
        uint range = p3At(p,3,p3Word(p,f+4)+i,0);
        if (promoted >= (range & 65535u) && promoted <= (range >> 16)) return seed;
    }
    return P3_NONE;
}

P3_FN bool p3GroupId(P3Plan p, uint group, uint key) {
    uint g = p3Row(p,16,group);
    P3_LOOP for (uint i=0; i<p3Word(p,g+3); ++i)
        if (p3At(p,17,p3Word(p,g+2)+i,0) == key) return true;
    return false;
}

P3_FN bool p3TerrainAllowed(P3Plan p, uint row, uint branch) {
    uint flags = p3At(p,10,row,2);
    return !(flags & 0x100u) && (!(flags & 0x200u) || p3Word(p,5) >= 4u)
        && (branch == 2u || !(flags & 2u));
}

P3_FN bool p3Context(P3Plan p, uint seed, P3_REF(P3Record, r)) {
    uint rng = ((seed & 0x01e3c78fu) << 3) | ((seed >> 4) & 0xe1c387u);
    uint branch = 2;
    if (p3Index(p3Next(rng),10000) >= p3Cfg(p,3))
        branch = p3Index(p3Next(rng),2) == 0 ? 1u : 0u;
    uint n = 0;
    P3_LOOP for (uint i=0; i<p3Count(p,9); ++i) if (p3At(p,9,i,1) == branch) ++n;
    if (n == 0) return false;
    uint ticket = p3Index(p3Next(rng),n);
    P3_LOOP for (uint i=0; i<p3Count(p,9); ++i) {
        if (p3At(p,9,i,1) != branch) continue;
        if (ticket == 0) { r.mode = i; break; }
        --ticket;
    }
    rng = ((seed >> 14) & 0x3fffu) | ((seed & 0x3fffu) << 14);
    n = 0;
    P3_LOOP for (uint i=0; i<p3Count(p,10); ++i) if (p3TerrainAllowed(p,i,branch)) ++n;
    if (n == 0) return false;
    ticket = p3Index(p3Next(rng),n);
    P3_LOOP for (uint i=0; i<p3Count(p,10); ++i) {
        if (!p3TerrainAllowed(p,i,branch)) continue;
        if (ticket == 0) { r.terrain = i; return true; }
        --ticket;
    }
    return false;
}

P3_FN uint p3TicketThreshold(uint baseBits, uint stepBits, uint capCut, uint pity) {
#ifdef __CUDACC__
    const float base = __uint_as_float(baseBits);
    const float step = __uint_as_float(stepBits);
    const float prob = __fadd_rn(base, __fmul_rn(__uint2float_rn(pity), step));
    const uint cut = __float2uint_rz(__fmul_rn(prob, 10000.0f));
    return min(capCut, cut);
#else
    precise float base = asfloat(baseBits);
    precise float step = asfloat(stepBits);
    precise float prod = float(pity) * step;
    precise float prob = base + prod;
    precise float scaled = prob * 10000.0f;
    return min(capCut, uint(scaled));
#endif
}

P3_FN bool p3CheapNonGrace(P3Plan p, P3Record r) {
    const uint mask = 0x001fc07fu;
    uint seed = r.seed | p3Word(p,9);
    uint rng = ((seed & mask) << 7) | ((seed >> 7) & mask);
    uint low = p3Cfg(p,10);
    uint attempts = low + p3Index(p3Next(rng),p3Cfg(p,11)-low+1);
    P3_LOOP for (uint i=0; i<p3Count(p,16); ++i) {
        uint kind = p3At(p,16,i,0);
        if (kind == 5 && !p3GroupId(p,i,r.terrain)) return false;
        if (kind == 8 && !p3GroupId(p,i,attempts)) return false;
        if (kind == 4) {
            uint a = p3At(p,10,r.terrain,4), b = p3At(p,10,r.terrain,5);
            if (!(a != 0 && p3GroupId(p,i,a)) && !(b != 0 && p3GroupId(p,i,b))) return false;
        }
    }
    return true;
}

P3_FN void p3GraceCriteria(P3Plan p, uint curGrace, uint mpGrace,
                           P3_REF(bool, hasAny), P3_REF(bool, curOk), P3_REF(bool, mpOk)) {
    hasAny = false;
    bool hasCur = false, hasMp = false;
    bool okCur = true, okMp = true;
    P3_LOOP for (uint i=0; i<p3Count(p,16); ++i) {
        uint g = p3Row(p,16,i);
        if (p3Word(p,g) != 1u) continue;
        hasAny = true;
        uint scope = p3Word(p,g+1);
        if (scope == 0u) {
            hasCur = true;
            if (curGrace == P3_NONE || !p3GroupId(p,i,curGrace)) okCur = false;
        } else {
            hasMp = true;
            if (mpGrace == P3_NONE || !p3GroupId(p,i,mpGrace)) okMp = false;
        }
    }
    curOk = hasCur && okCur;
    mpOk = hasMp && okMp;
}

P3_FN bool p3FinishingAccepted(P3Plan p, uint seed) {
    uint baseBits = p3Word(p,14), stepBits = p3Word(p,15), capCut = p3Cfg(p,15) >> 16;
    uint rng = seed & 0x0fffffffu;
    P3_LOOP for (uint pity=0; pity<=100u; ++pity) {
        uint cut = p3TicketThreshold(baseBits, stepBits, capCut, pity);
        if (p3Index(p3Next(rng), 10000u) < cut) return true;
    }
    return false;
}

P3_FN uint p3PaintingAttempts(P3Plan p, uint seed) {
    uint baseBits = p3Word(p,14), stepBits = p3Word(p,15), capCut = p3Cfg(p,15) >> 16;
    uint rng = ~(seed & 0x0fffffffu);
    P3_LOOP for (uint step=0; step<=255u; ++step) {
        uint cut = p3TicketThreshold(baseBits, stepBits, capCut, step);
        if (p3Index(p3Next(rng), 10000u) < cut) return step + 1u;
    }
    return 0u;
}

struct P3Slot { uint row; uint metadata; };
struct P3Slots { uint rows[7]; uint metadata[7]; uint count; };
P3_FN P3Slot p3ReadSlot(P3Slots slots, uint index) {
    P3Slot slot;
    slot.row=slots.rows[index];
    slot.metadata=slots.metadata[index];
    return slot;
}
P3_FN void p3SetSlot(P3_REF(P3Slots, slots), uint index, P3Slot slot) {
#ifdef __CUDACC__
    slots.rows[index]=slot.row;
    slots.metadata[index]=slot.metadata;
#else
    [unroll] for (uint i=0; i<7; ++i) {
        if (i==index) { slots.rows[i]=slot.row; slots.metadata[i]=slot.metadata; }
    }
#endif
}
struct P3Pool {
    P3Slots source;
    P3Slots prior;
    uint target;
    uint special;
    uint bonus;
    uint column;
    uint alternate;
    uint old;
};

P3_FN uint p3FindEffect(P3Plan p, uint id) {
    P3_LOOP for (uint i=0; i<p3Count(p,6); ++i) if (p3At(p,6,i,0) == id) return i;
    return P3_NONE;
}
P3_FN uint p3EffectId(P3Plan p, P3Slot slot) { return p3At(p,6,slot.row,0); }
P3_FN bool p3Conflict(P3Plan p, uint candidate, uint previous) {
    uint a = p3Row(p,6,candidate), b = p3Row(p,6,previous);
    return p3Word(p,a+1) == p3Word(p,b+1) ||
        (p3Word(p,a+3) & p3Word(p,b+3)) != 0 ||
        (p3Word(p,a+4) & p3Word(p,b+4)) != 0;
}
P3_FN uint p3UsedCategory(P3Plan p, P3Slots source, uint target, uint category, bool stage) {
    uint used=0;
    P3_LOOP for (uint j=0; j<source.count; ++j) {
        P3Slot slot=p3ReadSlot(source,j);
        if (j==target || (!stage && (slot.metadata&0x30000u)!=0)) continue;
        uint current=stage ? p3At(p,6,slot.row,2) : (slot.metadata>>8)&63u;
        if (current==category) ++used;
    }
    return used;
}

P3_FN uint p3EffectWeight(P3Plan p, P3Pool pool, uint i) {
    uint row = p3Row(p,6,i);
    uint weight = p3Word(p,row+8+pool.column);
    if (pool.alternate != 0) {
        uint section = pool.column == 1 ? 19u : 18u;
        if (p3Count(p,section) != 0) weight = p3At(p,section,i,0);
    }
    if (weight == 0 || p3Word(p,row) == pool.old) return 0;
    uint category=p3Word(p,row+2), cap=0;
    P3_LOOP for (uint k=0; k<p3Count(p,7); ++k) {
        uint r=p3Row(p,7,k);
        if (p3Word(p,r)==category) { cap=p3Word(p,r+(pool.column==2 ? 10u : 1u)); break; }
    }
    if (cap==0 || p3UsedCategory(p,pool.source,pool.target,category,pool.column==0)>=cap) return 0;
    uint flags = p3Word(p,row+7);
    if (((flags >> 1) & 1u) != pool.special ||
        (pool.column == 0 && (flags & 1u) != pool.bonus)) return 0;
    P3_LOOP for (uint j=0; j<pool.source.count; ++j)
        if (j != pool.target && p3Conflict(p,i,pool.source.rows[j])) return 0;
    P3_LOOP for (uint j=0; j<pool.prior.count; ++j)
        if (p3Conflict(p,i,pool.prior.rows[j])) return 0;
    return weight;
}

P3_FN uint p3DrawEffect(P3Plan p, P3Pool pool, P3_REF(uint, rng)) {
    uint sum = 0;
    P3_LOOP for (uint i=0; i<p3Count(p,6); ++i) sum += p3EffectWeight(p,pool,i);
    if (sum == 0) return P3_NONE;
    uint ticket = p3Index(p3Next(rng),sum+1);
    P3_LOOP for (uint i=0; i<p3Count(p,6); ++i) {
        uint w = p3EffectWeight(p,pool,i);
        if (w == 0) continue;
        if (ticket <= w) return i;
        ticket -= w;
    }
    return P3_NONE;
}

P3_FN uint p3Roll(P3Plan p, uint table, P3_REF(uint, rng)) {
    uint a = p3At(p,8,p3Next(rng),0);
    uint b = p3At(p,8,p3Next(rng),0);
    return min(100u,p3At(p,8,65536+2116*table+46*a+b,0));
}

P3_FN P3Slot p3Slot(P3Plan p, uint effect, uint roll, uint slot, uint flags, bool fill) {
    P3Slot result;
    result.row = effect;
    uint category = p3At(p,6,effect,5);
    if (fill && p3Count(p,20) != 0) category = p3At(p,20,effect,0);
    uint effectFlags = p3At(p,6,effect,6) | ((p3At(p,6,effect,7)&1u)<<2) | flags;
    result.metadata = roll | ((category | (slot == 0 ? 64u : 0u)) << 8) | (effectFlags << 16);
    return result;
}


P3_FN uint p3Promotion(P3Plan p, uint reserved, P3_REF(uint, rng)) {
    uint n = p3Cfg(p,0), marked = 0, promotion = 0;
    P3_LOOP for (uint i=0; i<p3Cfg(p,1); ++i)
        if (p3Index(p3Next(rng),10000) < p3Cfg(p,2)) ++promotion;
    if (promotion != 0 && p3Word(p,5) >= 3u) {
        uint order[7] = {0,1,2,3,4,5,6};
        for (uint i=0; i<7; ++i) {
            uint j = p3Index(p3Next(rng),7);
            uint save = order[i]; order[i] = order[j]; order[j] = save;
        }
        for (uint i=0; i<7 && promotion!=0; ++i) {
            uint j = order[i];
            if (j >= reserved && j < n) { marked |= 1u << (j-reserved); --promotion; }
        }
    }
    return marked;
}

P3_FN bool p3R4PivotAccepts(P3Plan p, uint rng) {
    uint bonus = p3Promotion(p,1,rng)&1u;
    uint id = p3At(p,5,65536*bonus+p3Next(rng),0);
    P3_LOOP for (uint i=0; i<p3Count(p,16); ++i)
        if (p3At(p,16,i,0)==2u && !p3GroupId(p,i,id)) return false;
    return true;
}

P3_FN bool p3PrimarySlotOk(P3Plan p, uint id, uint roll, bool checkRoll) {
    P3_LOOP for (uint i=0; i<p3Count(p,16); ++i) {
        uint g = p3Row(p,16,i);
        if (p3Word(p,g) != 2u) continue;
        bool ok = false;
        P3_LOOP for (uint j=0; j<p3Word(p,g+3); ++j) {
            uint a = p3Row(p,17,p3Word(p,g+2)+j);
            if (p3Word(p,a) == id && (!checkRoll || roll >= p3Word(p,a+1))) { ok = true; break; }
        }
        if (!ok) return false;
    }
    return true;
}

P3_FN bool p3Stage(P3Plan p, uint grace, P3_REF(uint, rng), P3_REF(P3Slots, slots), P3_REF(bool, isMp), P3_REF(bool, earlyReject)) {
    uint n = p3Cfg(p,0), reserved = uint(grace != P3_NONE);
    uint marked = p3Promotion(p,reserved,rng);
    P3Slots prior = slots;
    isMp = false;
    earlyReject = false;
    uint planFlags = p3Word(p,13);
    bool earlyPrimary = (planFlags & P3_TOTAL_AUXILIARY) != 0u && p3Count(p,5) != 0u;
    bool checkPrimaryRoll = !(p3Word(p,6) == 4u && (planFlags & P3_MASTERPIECE_UPGRADE) != 0u);
    P3_LOOP for (uint i=0; i<n-reserved; ++i) {
        P3Pool pool;
        pool.source = slots;
        pool.prior = prior;
        pool.target = P3_NONE;
        pool.old = P3_NONE;
        pool.bonus = (marked >> i)&1u;
        pool.special = uint(p3Word(p,3) == 0xd523u && i == 1u);
        pool.column = 0; pool.alternate = 0;
        uint row = P3_NONE;
        uint primaryId = P3_NONE;
        if (i == 0 && p3Count(p,5) != 0) {
            primaryId = p3At(p,5,65536*pool.bonus+p3Next(rng),0);
            if (earlyPrimary && !p3PrimarySlotOk(p, primaryId, 100u, false)) {
                earlyReject = true;
                return true;
            }
            row = p3FindEffect(p,primaryId);
        } else {
            P3_LOOP for (uint attempt=0; attempt<=1; ++attempt) {
                row = p3DrawEffect(p,pool,rng);
                if (row != P3_NONE || pool.bonus == 0) break;
                pool.bonus = 0;
            }
        }
        if (row == P3_NONE) return false;
        uint roll = p3Roll(p,p3Cfg(p,13),rng);
        if (i == 0 && earlyPrimary && checkPrimaryRoll && !p3PrimarySlotOk(p, primaryId, roll, true)) {
            earlyReject = true;
            return true;
        }
        p3SetSlot(slots,i,p3Slot(p,row,roll,i,0,false));
        ++slots.count;
    }
    uint rarity = p3Word(p,6);
    if ((p3Word(p,13) & P3_MASTERPIECE_CHECK) != 0u) {
        uint rev = p3Word(p,2);
        bool eligible = (rarity == 3u) || (rarity == 4u && rev == 2u && reserved != 0u);
        if (eligible) {
            uint mpCut = p3Cfg(p,15) & 0xFFFFu;
            isMp = p3Index(p3Next(rng), 10000u) < mpCut;
        }
        if (isMp) {
            uint row = p3FindEffect(p,1);
            if (row == P3_NONE) return false;
            p3SetSlot(slots,slots.count,p3Slot(p,row,0,slots.count,0x80u,false));
            ++slots.count;
        } else if (reserved != 0u) {
            uint row = p3FindEffect(p,grace);
            if (row == P3_NONE) return false;
            p3SetSlot(slots,slots.count,p3Slot(p,row,0,slots.count,2u,false));
            ++slots.count;
        }
    } else {
        if (reserved != 0u) {
            uint row = p3FindEffect(p,grace);
            if (row == P3_NONE) return false;
            p3SetSlot(slots,slots.count,p3Slot(p,row,0,slots.count,2u,false));
            ++slots.count;
        }
        if (rarity == 3u) {
            uint row = p3FindEffect(p,1);
            if (row == P3_NONE) return false;
            p3SetSlot(slots,slots.count,p3Slot(p,row,0,slots.count,0x84u,false));
            ++slots.count;
            isMp = true;
        }
    }
    return true;
}

P3_FN P3Slot p3Replace(P3Plan p, P3Record r, P3Slots slots, P3Slots prior, uint target, bool fill, uint counter, uint grade) {
    uint d = r.seed & 0x0fffffffu;
    uint rng = d + counter + grade * counter * (d >> 16) + 7u*(target << 16);
    P3Pool pool;
    P3_LOOP for (uint i=0; i<slots.count; ++i) {
        P3Slot slot = p3ReadSlot(slots,i);
        rng += p3EffectId(p,slot)*min(slot.metadata&255u,100u);
    }
    uint advance = (target + counter) & 31u;
    P3_LOOP for (uint i=0; i<advance; ++i) p3Next(rng);
    if (target < slots.count) {
        P3_LOOP for (uint i=0; i<p3Count(p,7); ++i) {
            uint row = p3Row(p,7,i);
            if (p3UsedCategory(p,slots,target,p3Word(p,row),false) < p3Word(p,row+2)) {
                // Allocation only advances the RNG; replacement uses pre-allocation capacities.
                p3Next(rng);
                break;
            }
        }
    }
    pool.source = slots; pool.prior = prior;
    pool.target = target; pool.bonus = 0;
    // Persisted special pool applies whenever replacing Calamity slot 2 (index 1).
    pool.special = uint(p3Word(p,3) == 0xd523u && target == 1u && target < slots.count);
    pool.column = fill ? 2u : 1u;
    pool.alternate = p3At(p,9,r.mode,7);
    pool.old = P3_NONE;
    if (target < slots.count) pool.old = p3EffectId(p,p3ReadSlot(slots,target));
    uint row = p3DrawEffect(p,pool,rng);
    P3Slot result;
    result.row = P3_NONE; result.metadata = 0;
    if (row != P3_NONE) {
        uint roll = p3Roll(p,p3Cfg(p,fill ? 14u : 13u),rng);
        result = p3Slot(p,row,roll,target,0,fill);
    }
    return result;
}

P3_FN bool p3Finalize(P3Plan p, P3Record r, P3_REF(P3Slots, slots)) {
    uint rarity = p3Word(p,6);
    P3Slots prior = slots;
    prior.count = 0;
    P3_LOOP for (uint i=0; i<slots.count; ++i) {
        P3Slot old = p3ReadSlot(slots,i);
        if ((old.metadata & 0x24000u) != 0 || p3EffectId(p,old) == 1) continue;
        P3Slot candidate = p3Replace(p,r,slots,prior,i,false,0u,rarity);
        if (candidate.row == P3_NONE) return false;
        p3SetSlot(prior,prior.count,candidate);
        ++prior.count;
        if (p3At(p,6,old.row,1) != 0 && (old.metadata & 0x64000u) == 0 &&
            (candidate.metadata & 0x40000u) != 0) {
            p3SetSlot(slots,i,candidate);
            break;
        }
    }
    if (rarity == 4u) {
        uint occupied = 0;
        bool placeholder = false;
        P3_LOOP for (uint i=0; i<slots.count; ++i) {
            P3Slot slot = p3ReadSlot(slots,i);
            if (p3At(p,6,slot.row,1) == 0) continue;
            ++occupied;
            if (p3EffectId(p,slot) == 1u) placeholder = true;
        }
        if (occupied < 6 && placeholder) {
            prior.count = 0;
            if ((p3Word(p,13) & P3_MASTERPIECE_CHECK) != 0u) {
                P3_LOOP for (uint i=0; i<slots.count; ++i) {
                    P3Slot old = p3ReadSlot(slots,i);
                    if ((old.metadata & 0x24000u) != 0 || p3EffectId(p,old) == 1u) continue;
                    P3Slot cand = p3Replace(p,r,slots,prior,i,true,0u,5u);
                    if (cand.row == P3_NONE) return false;
                    p3SetSlot(prior,prior.count,cand);
                    ++prior.count;
                }
            }
            P3Slot candidate = p3Replace(p,r,slots,prior,occupied,true,0u,5u);
            if (candidate.row == P3_NONE || slots.count >= 7) return false;
            p3SetSlot(slots,slots.count,candidate);
            ++slots.count;
        }
    }
    return true;
}

P3_FN bool p3ApplyR5Revision(P3Plan p, P3Record r, P3_REF(P3Slots, slots)) {
    if (slots.count != 6u) return false;
    uint attempts = p3PaintingAttempts(p, r.seed);
    if (attempts == 0u) return false;
    P3Slots emptyPrior = slots;
    emptyPrior.count = 0;
    P3Slot painted = p3Replace(p, r, slots, emptyPrior, slots.count, true, attempts, 5u);
    if (painted.row == P3_NONE) return false;
    uint insertAt = slots.count;
    P3_LOOP for (uint i=0; i<slots.count; ++i) {
        if ((p3ReadSlot(slots, i).metadata & 0x20000u) != 0u) { insertAt = i; break; }
    }
    P3_LOOP for (uint i=6u; i>0u; --i) {
        if (i > insertAt && i <= slots.count) {
            p3SetSlot(slots, i, p3ReadSlot(slots, i - 1u));
        }
    }
    p3SetSlot(slots, insertAt, painted);
    ++slots.count;
    return true;
}

P3_FN bool p3ApplyR4MasterpieceUpgrade(P3Plan p, P3Record r, uint mpGrace, P3_REF(P3Slots, slots)) {
    uint d = r.seed & 0x0fffffffu;
    uint rng = ((d + 5u) << 16) + 5u + (d >> 16);
    P3Slots upgraded;
    upgraded.count = 0;
    for (uint i=0; i<7; ++i) { upgraded.rows[i] = 0; upgraded.metadata[i] = 0; }
    P3_LOOP for (uint i=0; i<slots.count; ++i) {
        P3Slot s = p3ReadSlot(slots, i);
        if (p3EffectId(p, s) == 1u) continue;
        uint oldRoll = s.metadata & 255u;
        uint newRoll = p3Roll(p, p3Cfg(p, 14u), rng);
        if (newRoll > oldRoll) {
            s.metadata = (s.metadata & ~255u) | newRoll;
        }
        p3SetSlot(upgraded, upgraded.count, s);
        ++upgraded.count;
    }
    uint gRow = p3FindEffect(p, mpGrace);
    if (gRow == P3_NONE || upgraded.count >= 7u) return false;
    p3SetSlot(upgraded, upgraded.count, p3Slot(p, gRow, 0u, upgraded.count, 0x82u, false));
    ++upgraded.count;
    slots = upgraded;
    return true;
}

P3_FN bool p3EffectAlternative(P3Plan p, uint g, uint id, uint roll) {
    P3_LOOP for (uint i=0; i<p3Word(p,g+3); ++i) {
        uint a = p3Row(p,17,p3Word(p,g+2)+i);
        if (p3Word(p,a) == id && roll >= p3Word(p,a+1)) return true;
    }
    return false;
}

P3_FN bool p3EffectsMatch(P3Plan p, P3Slots slots) {
    bool hasPrimary = false, hasStar = false;
    uint first = P3_NONE;
    P3_LOOP for (uint i=0; i<p3Count(p,16); ++i)
        if (p3At(p,16,i,0) == 2u) hasPrimary = true;
    P3_LOOP for (uint i=0; i<slots.count; ++i) {
        P3Slot slot = p3ReadSlot(slots,i);
        uint id = p3EffectId(p,slot);
        if ((slot.metadata & 0x20000u) != 0 || id == 1u || id == P3_NONE) continue;
        if (first == P3_NONE) first = i;
        hasStar = hasStar || (slot.metadata & 0x40000u) != 0;
    }
    if ((p3Word(p,13) & 2u) != 0 && !hasStar) return false;
    uint masks[7];
    uint occurrenceCount = 0;
    P3_LOOP for (uint i=0; i<p3Count(p,16); ++i) {
        uint g = p3Row(p,16,i), kind = p3Word(p,g);
        if (kind != 2 && kind != 3 && kind != 9 && kind != 11) continue;
        uint matches = 0;
        P3_LOOP for (uint j=0; j<slots.count; ++j) {
            P3Slot slot = p3ReadSlot(slots,j);
            uint id = p3EffectId(p,slot);
            if (kind == 2 && j != first) continue;
            if (kind == 3 && ((hasPrimary && j == first) ||
                (slot.metadata & 0x20000u) != 0 || id == 1u)) continue;
            if (kind == 11 && hasPrimary && j == 0) continue;
            uint scope = p3Word(p,g+1);
            if (kind == 9 && ((scope == 1 && j != 0) || (scope == 2 && j == 0))) continue;
            if (p3EffectAlternative(p,g,id,slot.metadata & 255u)) matches |= 1u << j;
        }
        if (matches == 0) return false;
        if (kind == 9) {
            if (occurrenceCount >= slots.count) return false;
            masks[occurrenceCount++] = matches;
        }
    }
    if (occurrenceCount == 0) return true;
    uint reachable[4] = {1,0,0,0};
    P3_LOOP for (uint g=0; g<occurrenceCount; ++g) {
        uint next[4] = {0,0,0,0};
        P3_LOOP for (uint mask=0; mask<(1u << slots.count); ++mask) {
            if ((reachable[mask >> 5] & (1u << (mask&31))) == 0) continue;
            uint available = masks[g] & ~mask;
            P3_LOOP for (uint j=0; j<slots.count; ++j) {
                uint bit=1u<<j;
                if ((available&bit) != 0) {
                    uint to = mask | bit;
                    next[to >> 5] |= 1u << (to&31);
                }
            }
        }
        for (uint j=0; j<4; ++j) reachable[j] = next[j];
    }
    return (reachable[0]|reachable[1]|reachable[2]|reachable[3]) != 0;
}

P3_FN void p3Effects(P3Plan p, P3_REF(P3Record, r), bool filtering) {
    uint rng = r.seed, grace = P3_NONE, mpGrace = P3_NONE;
    uint planFlags = p3Word(p,13);
    bool hasGrace = (planFlags & 1u) != 0u;
    bool hasMpUpgrade = (planFlags & P3_MASTERPIECE_UPGRADE) != 0u;
    if (hasGrace) {
        uint raw = p3At(p,4,p3Next(rng),0);
        if (hasMpUpgrade) {
            grace = raw & 0xFFFFu;
            mpGrace = raw >> 16;
        } else {
            grace = raw;
        }
    } else if (hasMpUpgrade) {
        uint tmp = r.seed;
        mpGrace = p3At(p,4,p3Next(tmp),0);
    }
    // Shipped R4Primary already excludes these trials before materialization.
    if (!filtering && (planFlags & P3_R4_PRIMARY_PIVOT) != 0u) {
        if (!p3R4PivotAccepts(p,rng)) {
            r.flags = (r.flags & ~P3_NATURAL) | P3_PIVOT_REJECT;
            return;
        }
    }
    if (!p3Context(p,r.seed | p3Word(p,9),r)) { r.flags |= P3_FAULT; return; }
    bool hasGraceCriteria = false, curGraceOk = false, mpGraceOk = false;
    p3GraceCriteria(p, grace, mpGrace, hasGraceCriteria, curGraceOk, mpGraceOk);
    if ((planFlags & P3_TOTAL_AUXILIARY) != 0u) {
        if (!p3CheapNonGrace(p, r)) return;
        if (hasGraceCriteria && !curGraceOk && !mpGraceOk) return;
    }
    P3Slots slots;
    slots.count = 0;
    for (uint i=0; i<7; ++i) { slots.rows[i] = 0; slots.metadata[i] = 0; }
    bool isMp = false;
    bool earlyReject = false;
    if (!p3Stage(p,grace,rng,slots,isMp,earlyReject)) { r.flags |= P3_FAULT; return; }
    if (earlyReject) return;
    uint stageLen = slots.count;
    uint rarity = p3Word(p,6);
    if (rarity == 4u || (planFlags & P3_FIRST_CLEAR_REVEAL) != 0u) {
        if (!p3Finalize(p,r,slots)) { r.flags |= P3_FAULT; return; }
    }
    if ((planFlags & P3_R5_REVISION) != 0u) {
        if (!p3ApplyR5Revision(p,r,slots)) { r.flags |= P3_FAULT; return; }
    }
    if (!p3CheapNonGrace(p,r)) return;
    bool finishedOk = false;
    if (isMp && hasMpUpgrade && mpGraceOk) {
        finishedOk = p3FinishingAccepted(p, r.seed);
    }
    if (hasGraceCriteria) {
        bool curValid = !isMp && curGraceOk;
        if (!curValid && !finishedOk) return;
    }
    r.flags |= P3_CHEAP;
    if (rarity == 4u && finishedOk && slots.count > stageLen) {
        if (!p3ApplyR4MasterpieceUpgrade(p,r,mpGrace,slots)) { r.flags |= P3_FAULT; return; }
    }
    if (p3EffectsMatch(p,slots)) r.flags |= P3_EFFECT;
}


// A wave keeps the parent draws needed to replay it in display order. The
// general pool remains an ordered view of the roster, including substitutions.
struct P3Roster {
    uint difficulty;
    uint assembly;
    uint branch;
    uint bad;
    uint terrainClass;
    uint terrainGate;
    uint kind;
    uint selector;
    uint skip;
};
struct P3Wave {
    uint pool;
    uint special;
    uint common;
    uint local;
    float budget;
    uint highest;
};
struct P3Waves { P3Wave wave[5]; uint removed[5]; };
struct P3Blocks { uint bits[32]; };
P3_FN void p3Remove(P3_REF(P3Waves,waves), uint index, uint row) {
#ifdef __CUDACC__
    waves.removed[index]=row;
#else
    [unroll] for (uint i=0; i<5; ++i) if (i==index) waves.removed[i]=row;
#endif
}
P3_FN P3Wave p3ReadWave(P3Waves waves, uint index) {
#ifdef __CUDACC__
    return waves.wave[index];
#else
    P3Wave wave=waves.wave[0];
    [unroll] for (uint i=1; i<5; ++i) if (index==i) wave=waves.wave[i];
    return wave;
#endif
}
P3_FN void p3SetWave(P3_REF(P3Waves,waves), uint index, P3Wave wave) {
#ifdef __CUDACC__
    waves.wave[index]=wave;
#else
    [unroll] for (uint i=0; i<5; ++i) if (i==index) waves.wave[i]=wave;
#endif
}

P3_FN uint p3RosterPool(P3Plan p, P3Roster c, uint i) {
    uint e = p3Row(p,11,i), attrs = p3Word(p,e+6);
    uint role = (attrs >> 16)&255u;
    bool rare = role == 4 || role == 5;
    if ((p3Word(p,e+5) & c.difficulty) == 0 ||
        (p3Word(p,e+4) & c.bad) != 0 ||
        (p3Word(p,e) == 0xbb7a1u && (c.assembly & 0x10000000u) == 0)) return 0;
    if (c.selector != 0 && !rare) {
        if (((attrs >> 8)&255u) != c.selector) return 0;
    } else {
        uint terrain = attrs >> 24;
        if (c.terrainGate != 0 && terrain != 0 && terrain != c.terrainClass) return 0;
        uint traits = p3At(p,12,i,0);
        bool kind = (traits&1u) != 0 ? (traits&2u) != 0 : c.kind != 0;
        if ((c.kind != 0 && !kind) || (c.kind == 0 && kind && !rare)) return 0;
    }
    if (rare) return role == 4 ? 2u : 4u;
    return 1u | ((role == 0 || role == 2) ? 8u : 16u);
}

P3_FN bool p3Sibling(P3Plan p, uint a, uint b) {
    uint sa = p3At(p,11,a,6)&255u;
    return sa != 0 && sa == (p3At(p,11,b,6)&255u);
}
P3_FN bool p3Available(P3Plan p, P3Roster c, P3Waves waves, uint step, uint pool, uint i) {
    if ((p3RosterPool(p,c,i) & pool) == 0) return false;
    if (c.branch == 0) {
        P3_LOOP for (uint j=0; j<step; ++j) {
            uint old = waves.removed[j];
            if (old != P3_NONE && (i == old || p3Sibling(p,i,old))) return false;
        }
    }
    return true;
}

P3_FN uint p3Substitute(P3Plan p, P3Roster c, uint common, P3_REF(uint, cycle)) {
    uint picked = common;
    if (cycle == P3_NONE) {
        cycle = 0;
    } else {
        P3_LOOP for (; cycle<p3Count(p,11); ++cycle) {
            if (cycle != common && p3Sibling(p,cycle,common) && (p3RosterPool(p,c,cycle)&1u)) {
                return cycle++;
            }
        }
        cycle = 0;
    }
    return picked;
}

P3_FN uint p3PickEnemy(P3Plan p, P3Roster c, P3Waves waves, uint step, P3Wave wave,
                      uint ticket, bool ordinalFromRng, P3_REF(uint, local)) {
    float best = 0.0f;
    uint ties = 0;
    uint result = P3_NONE;
    P3_LOOP for (uint phase=0; phase<2; ++phase) {
        uint cycle = P3_NONE;
        P3_LOOP for (uint i=0; i<p3Count(p,11); ++i) {
            if (!p3Available(p,c,waves,step,wave.pool,i)) continue;
            uint row = i;
            uint role = (p3At(p,11,i,6)>>16)&255u;
            if (wave.common != P3_NONE && (role == 0 || role == 2))
                row = p3Substitute(p,c,wave.common,cycle);
            float cost = p3Float(p3At(p,11,row,1));
            if (cost > wave.budget) continue;
            if (phase == 0) {
                if (wave.highest != 0) {
                    if (cost < best) continue;
                    if (cost > best) { best = cost; ties = 0; }
                }
                ++ties;
            } else if (wave.highest == 0 || cost == best) {
                if (ticket == 0) { result = row; break; }
                --ticket;
            }
        }
        if (phase == 0) {
            if (ties == 0) break;
            if (ordinalFromRng) ticket = p3Next(local);
            ticket %= ties;
        }
    }
    return result;
}

P3_FN P3Wave p3BuildWave(P3Plan p, P3Roster c, P3Waves waves, uint step, float budget,
                        P3_REF(uint, parent)) {
    P3Wave wave;
    wave.pool = 1; wave.special = P3_NONE; wave.common = P3_NONE;
    wave.budget = budget; wave.highest = 0; wave.local = 0;
    if (c.branch == 0) {
        bool five = false;
        P3_LOOP for (uint i=0; i<p3Count(p,11); ++i) {
            if (p3Available(p,c,waves,step,4,i)) { five = true; break; }
        }
        if (five && step != 0) five = p3Index(p3Next(parent),10000) >= p3Cfg(p,8);
        wave.pool = five ? 4u : 2u;
        wave.highest = 1;
    } else if (c.branch == 1 && step == 0) {
        wave.pool = 4; wave.highest = 1;
    } else if (c.skip == 0) {
        P3_LOOP for (uint pick=0; pick<2; ++pick) {
            wave.pool = pick == 0 ? 16u : 8u;
            uint ticket = p3Next(parent), unused = 0;
            uint row = p3PickEnemy(p,c,waves,step,wave,ticket,false,unused);
            if (pick == 0 && row != P3_NONE) {
                wave.special = row;
                wave.budget = p3Sub(wave.budget,p3Float(p3At(p,11,row,1)));
            }
            if (pick == 1) wave.common = row;
        }
        wave.pool = 1;
    }
    wave.local = p3Next(parent);
    return wave;
}

P3_FN bool p3Blocked(P3Plan p, P3Blocks blocked, uint key) {
    uint lo=0, hi=p3Count(p,14);
    P3_LOOP while (lo<hi) {
        uint mid = lo+(hi-lo)/2;
        if (p3At(p,14,mid,0) < key) lo=mid+1; else hi=mid;
    }
    if (lo >= p3Count(p,14) || p3At(p,14,lo,0) != key) return false;
    return (blocked.bits[lo >> 5] & (1u << (lo&31u))) != 0;
}
struct P3RulePicks { uint row[3]; };
P3_FN void p3SetRule(P3_REF(P3RulePicks,picks),uint index,uint row) {
    if (index==0) picks.row[0]=row;
    else if (index==1) picks.row[1]=row;
    else picks.row[2]=row;
}
P3_FN bool p3AllowRule(P3Plan p, P3Blocks blocked, P3RulePicks picks, uint attempt,
                       uint i, uint mode, float remaining, float budget) {
    uint r=p3Row(p,13,i), key=p3Word(p,r), flags=p3Word(p,r+3);
    if (p3Word(p,r+2) == 0 || !(flags&1u) ||
        ((flags&14u) != 0 && (flags&mode) == 0) || p3Blocked(p,blocked,key)) return false;
    P3_LOOP for (uint j=0; j<attempt; ++j) {
        uint old = p3Row(p,13,picks.row[j]);
        if (p3Word(p,old)==key) return false;
        if (key == 0) continue;
        uint active = p3Word(p,r+6);
        for (uint k=0; k<2; ++k) {
            uint g=p3Word(p,r+4+k);
            if ((active&(1u<<k)) != 0 && (g==p3Word(p,old+4) || g==p3Word(p,old+5))) return false;
        }
    }
    float cost=p3Float(p3Word(p,r+1));
    if (attempt == 1) {
        float delta=p3Sub(remaining,budget);
        if ((delta<0.0f && cost>=0.0f) || (delta>0.0f && cost<=0.0f)) return false;
    } else if (attempt == 2) {
        if ((remaining<0.0f && cost>0.0f) || (remaining>0.0f && cost<0.0f)) return false;
        if (remaining != 0.0f && p3Abs(cost)>p3Abs(remaining)) return false;
    }
    return true;
}

P3_FN uint p3Rules(P3Plan p, P3Record r, P3Blocks blocked, P3_REF(P3RulePicks,picks)) {
    uint rng=r.seed, rev=p3Word(p,2);
    uint mode=0, flags=p3Word(p,9);
    if ((flags&0x20000000u) != 0) mode=8;
    else if ((flags&0x10000000u) != 0) mode=4;
    else if (p3Word(p,5)==4u) mode=2;
    float budget=float(1u+p3Index(p3Next(rng),5)), remaining=budget;
    uint count=0;
    P3_LOOP for (uint attempt=0; attempt<3; ++attempt) {
        float best=remaining==0.0f ? p3Float(0x7f7fffffu) : 0.0f;
        uint total=0, ticket=0, chosen=P3_NONE;
        P3_LOOP for (uint phase=0; phase<2; ++phase) {
            P3_LOOP for (uint i=0; i<p3Count(p,13); ++i) {
                if (!p3AllowRule(p,blocked,picks,attempt,i,mode,remaining,budget)) continue;
                uint rrow=p3Row(p,13,i), weight=p3Word(p,rrow+2);
                float cost=p3Abs(p3Float(p3Word(p,rrow+1)));
                if (attempt==2) {
                    if (phase==0) {
                        if (remaining==0.0f ? cost>best : cost<best) continue;
                        if (cost!=best) { best=cost; total=0; }
                    } else if (cost!=best) continue;
                }
                if (phase==0) {
                    total += weight;
                } else {
                    if (ticket<weight) { chosen=i; break; }
                    ticket-=weight;
                }
            }
            if (phase==0) {
                if (total==0) break;
                ticket=p3RuleTicket(rng,rev,total);
            }
        }
        if (chosen==P3_NONE) break;
        p3SetRule(picks,count++,chosen);
        remaining=p3Sub(remaining,p3Float(p3At(p,13,chosen,1)));
        if (rev==1 && remaining==0.0f) break;
    }
    return count;
}

struct P3Observe {
    uint phase;
    uint group;
    uint found;
    uint wraith;
    uint possessed;
};
P3_FN void p3ObserveEnemy(P3Plan p, uint row, P3_REF(P3Observe, obs),
                         P3_REF(P3Blocks, blocked)) {
    if (obs.phase==0) {
        uint dense=p3At(p,11,row,3);
        if (dense!=P3_NONE) {
#ifdef __CUDACC__
            blocked.bits[dense>>5] |= 1u << (dense&31u);
#else
            [unroll] for (uint i=0; i<32; ++i)
                if (i==(dense>>5)) blocked.bits[i] |= 1u << (dense&31u);
#endif
        }
        return;
    }
    uint key=p3At(p,11,row,0);
    if (obs.phase==1) {
        // Shader Model 5 evaluates both sides of boolean expressions.
        // Ineligible rows must leave the Wraith stream untouched.
        if (obs.found || (p3At(p,12,row,0)&4u)==0) return;
        if (p3Index(p3Next(obs.wraith),10000)<=p3Cfg(p,12)) {
            obs.found=1; obs.possessed=key;
        }
        return;
    }
    uint g=p3Row(p,16,obs.group), kind=p3Word(p,g);
    P3_LOOP for (uint i=0; i<p3Word(p,g+3); ++i) {
        uint a=p3Row(p,17,p3Word(p,g+2)+i);
        if (key==p3Word(p,a) && (kind==7 || (p3Word(p,a+2)&255u)==0))
            obs.found=1;
    }
}

P3_FN void p3AdvancePositions(P3Plan p, uint terrain, uint waves, P3_REF(uint,parent)) {
    P3_LOOP for (uint wave=0; wave<waves; ++wave) {
        P3_LOOP for (uint slot=0; slot<6; ++slot) {
            uint n=0;
            P3_LOOP for (uint i=0; i<p3Count(p,15); ++i) {
                uint r=p3Row(p,15,i);
                if (p3Word(p,r)==terrain && p3Word(p,r+2)!=0 &&
                    (wave!=0 || p3Word(p,r+3)==0) && (p3Word(p,r+1)&(1u<<slot))) ++n;
            }
            if (n>1) p3Next(parent);
        }
    }
}

P3_FN void p3Auxiliary(P3Plan p, P3_REF(P3Record,r)) {
    if ((r.flags&P3_PIVOT_REJECT) != 0) return;
    // Rust certifies the auxiliary materializer for the pinned resource plan.
    if ((p3Word(p,13)&P3_TOTAL_AUXILIARY) != 0 && (r.flags&P3_EFFECT) == 0) return;
    P3Roster c;
    c.difficulty=1u<<(p3Word(p,5)-1);
    c.assembly=p3Word(p,9);
    c.branch=p3At(p,9,r.mode,1);
    uint terrain=p3Row(p,10,r.terrain);
    c.bad=uint(p3Word(p,terrain+1)!=0) | ((p3Word(p,terrain+2)&3u)<<1);
    c.terrainClass=p3Word(p,terrain+3);
    uint seed=r.seed|c.assembly;
    uint descriptor=((seed>>3)&0x1e3c78fu) | ((seed&0xe1c387u)<<4);
    c.terrainGate=uint(p3Index(p3Next(descriptor),10000)<p3Cfg(p,4));
    c.kind=uint(p3Index(p3Next(descriptor),10000)<p3Cfg(p,5));
    c.skip=uint(p3Index(p3Next(descriptor),10000)<p3Cfg(p,6));
    c.selector=0;
    if (c.branch!=0 && p3Cfg(p,9)!=0) {
        if (p3Index(p3Next(descriptor),10000)<p3Cfg(p,7)) {
            c.selector=p3Cfg(p,9);
            if (c.branch==2) { c.terrainGate=0; c.kind=0; }
        }
    }
    uint numWaves=0;
    P3_LOOP while (numWaves<5 && p3Float(p3At(p,9,r.mode,numWaves+2))>0.0f) ++numWaves;
    bool useOccurrences=false;
    P3_LOOP for (uint i=0; i<p3Count(p,16); ++i)
        if (p3At(p,16,i,0)==10) useOccurrences=true;

    P3Waves waves;
    for (uint i=0; i<5; ++i) {
        waves.removed[i]=P3_NONE;
        waves.wave[i].pool=0; waves.wave[i].special=P3_NONE; waves.wave[i].common=P3_NONE;
        waves.wave[i].local=0; waves.wave[i].budget=0; waves.wave[i].highest=0;
    }
    P3Blocks blocked;
    for (uint i=0; i<32; ++i) blocked.bits[i]=0;
    uint parent=r.seed;
    P3Observe obs;
    obs.phase=0; obs.group=0; obs.found=0; obs.wraith=0; obs.possessed=P3_NONE;
    bool enemiesMatch=true, occurrenceMatch=true;
    P3_LOOP for (uint phase=0; phase<2+p3Count(p,16); ++phase) {
        obs.phase=phase; obs.found=0;
        if (phase==1) {
            if (!useOccurrences || (r.flags&P3_EFFECT)==0) continue;
            p3AdvancePositions(p,p3Word(p,terrain),numWaves,parent);
            obs.wraith=parent;
        }
        if (phase>=2) {
            if ((r.flags&P3_EFFECT)==0) break;
            obs.group=phase-2;
            uint g=p3Row(p,16,obs.group), kind=p3Word(p,g);
            if ((kind!=7 && kind!=10) || (kind==7 && useOccurrences)) continue;
            if (kind==10 && obs.possessed!=P3_NONE) {
                P3_LOOP for (uint i=0; i<p3Word(p,g+3); ++i) {
                    uint a=p3Row(p,17,p3Word(p,g+2)+i);
                    if (p3Word(p,a)==obs.possessed) obs.found=1;
                }
            }
        }
        P3_LOOP for (uint i=0; i<numWaves && !obs.found; ++i) {
            uint index=(c.branch==2 || phase==0) ? i : numWaves-1-i;
            if (phase==0) {
                uint budgetIndex=c.branch==2 ? i : numWaves-1-i;
                float budget=p3Float(p3At(p,9,r.mode,budgetIndex+2));
                P3Wave built=p3BuildWave(p,c,waves,index,budget,parent);
                p3SetWave(waves,index,built);
            }
            P3Wave wave=p3ReadWave(waves,index);
            if (wave.special!=P3_NONE) p3ObserveEnemy(p,wave.special,obs,blocked);
            uint local=wave.local;
            P3_LOOP for (uint draw=0; wave.budget>0.0f && !obs.found; ++draw) {
                uint row=p3PickEnemy(p,c,waves,index,wave,0,true,local);
                if (row==P3_NONE) break;
                if (phase==0 && c.branch==0) p3Remove(waves,index,row);
                p3ObserveEnemy(p,row,obs,blocked);
                if (wave.highest!=0) break;
                float next=p3Sub(wave.budget,p3Float(p3At(p,11,row,1)));
                if (!(next<wave.budget) || draw>=65536) { r.flags|=P3_FAULT; return; }
                wave.budget=next;
            }
        }
        if (phase>=2 && !obs.found) {
            if (p3At(p,16,obs.group,0)==7) enemiesMatch=false; else occurrenceMatch=false;
        }
    }
    P3RulePicks picks;
    for (uint i=0; i<3; ++i) picks.row[i]=0;
    uint count=p3Rules(p,r,blocked,picks);
    if ((r.flags&P3_EFFECT)==0 || !enemiesMatch) return;
    P3_LOOP for (uint i=0; i<p3Count(p,16); ++i) {
        if (p3At(p,16,i,0)!=6) continue;
        bool hit=false;
        for (uint j=0; j<count; ++j) {
            uint key=p3At(p,13,picks.row[j],0);
            if (key!=0 && p3GroupId(p,i,key)) hit=true;
        }
        if (!hit) return;
    }
    r.flags|=P3_ENEMY_RULE;
    if (occurrenceMatch) r.flags|=P3_OCCURRENCE;
}

P3_FN uint p3SelfTestValue(uint lane) {
    uint rng=0x01234567u;
    if (lane==0) return p3RuleTicket(rng,1,257);
    if (lane==1) return p3RuleTicket(rng,2,257);
    if (lane==2) return p3Index(65535,0x40000001u);
    return rng;
}
