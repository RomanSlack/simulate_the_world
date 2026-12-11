//! Guard for determinism rule 4: no float atomics in any lighting accumulation
//! (summation order varies run to run). Scans compiled SPIR-V exactly (opcodes) and
//! Slang sources heuristically; `tests` run both over every shader in this crate.

/// SPIR-V float atomic opcodes (SPV_EXT_shader_atomic_float_add, _min_max).
pub const FLOAT_ATOMIC_OPCODES: &[(u32, &str)] =
    &[(6035, "OpAtomicFAddEXT"), (5614, "OpAtomicFMinEXT"), (5615, "OpAtomicFMaxEXT")];

/// Float atomic instructions in a SPIR-V module: (name, word offset). Errors if the
/// bytes are not a well-formed little-endian SPIR-V module.
pub fn scan_spirv(bytes: &[u8]) -> Result<Vec<(&'static str, usize)>, String> {
    if !bytes.len().is_multiple_of(4) || bytes.len() < 20 {
        return Err(format!("not SPIR-V: {} bytes", bytes.len()));
    }
    let words: Vec<u32> = bytes.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    if words[0] != 0x0723_0203 {
        return Err(format!("bad SPIR-V magic {:#x}", words[0]));
    }
    let mut found = Vec::new();
    let mut i = 5; // header: magic, version, generator, bound, schema
    while i < words.len() {
        let count = (words[i] >> 16) as usize;
        let opcode = words[i] & 0xffff;
        if count == 0 || i + count > words.len() {
            return Err(format!("malformed instruction at word {i}"));
        }
        if let Some(&(_, name)) = FLOAT_ATOMIC_OPCODES.iter().find(|(op, _)| *op == opcode) {
            found.push((name, i));
        }
        i += count;
    }
    Ok(found)
}

/// Lines of Slang source that look like float atomics: an `Interlocked*` call on a line
/// that mentions a float type, or an atomic float type. Heuristic; the SPIR-V scan is the
/// exact check.
pub fn scan_slang(source: &str) -> Vec<(usize, String)> {
    let floaty = ["float", "half", "double"];
    source
        .lines()
        .enumerate()
        .filter(|(_, l)| {
            let code = l.split("//").next().unwrap_or("");
            let interlocked = code.contains("Interlocked") && floaty.iter().any(|f| code.contains(f));
            let atomic_type = ["Atomic<float", "Atomic<half", "Atomic<double", "atomic<f32", "atomic<f16"]
                .iter()
                .any(|t| code.contains(t));
            interlocked || atomic_type
        })
        .map(|(n, l)| (n + 1, l.to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn module(body: &[u32]) -> Vec<u8> {
        let mut w = vec![0x0723_0203, 0x0001_0500, 0, 16, 0];
        w.extend_from_slice(body);
        w.iter().flat_map(|x| x.to_le_bytes()).collect()
    }

    #[test]
    fn spirv_scanner_catches_a_planted_float_atomic() {
        // OpCapability Shader (2 words), then OpAtomicFAddEXT %t %r %ptr %scope %sem %v (7 words).
        let planted = module(&[(2 << 16) | 17, 1, (7 << 16) | 6035, 1, 2, 3, 4, 5, 6]);
        assert_eq!(scan_spirv(&planted).unwrap(), vec![("OpAtomicFAddEXT", 7)]);
        // Integer atomic (OpAtomicIAdd 234) is allowed.
        let clean = module(&[(7 << 16) | 234, 1, 2, 3, 4, 5, 6]);
        assert!(scan_spirv(&clean).unwrap().is_empty());
        assert!(scan_spirv(&[1, 2, 3]).is_err());
    }

    #[test]
    fn slang_scanner_catches_a_planted_float_atomic() {
        let src = "uint a; InterlockedAdd(counts[i], 1u);\nInterlockedAdd(sum_float[i], float(v));\n// InterlockedAdd(float)\n";
        let hits = scan_slang(src);
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].0, 2);
        assert_eq!(scan_slang("RWStructuredBuffer<Atomic<float>> acc;").len(), 1);
    }

    #[test]
    fn no_float_atomics_in_lighting_shaders() {
        for (name, spv) in crate::spirv::ALL {
            let hits = scan_spirv(spv).unwrap();
            assert!(hits.is_empty(), "{name}: float atomics {hits:?}");
        }
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("shaders");
        let mut n = 0;
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_some_and(|x| x == "slang") {
                let hits = scan_slang(&std::fs::read_to_string(&p).unwrap());
                assert!(hits.is_empty(), "{}: {hits:?}", p.display());
                n += 1;
            }
        }
        assert!(n >= 3 && !crate::spirv::ALL.is_empty());
    }
}
