#[cfg(target_arch = "x86_64")]
use std::arch::x86_64::{__cpuid, __cpuid_count, __get_cpuid_max};

#[cfg(target_arch = "x86")]
use std::arch::x86::{__cpuid, __cpuid_count, __get_cpuid_max};

// AMD CPUID function numbers (APM Vol. 3, Appendix E)
const CPUID_FN_BASIC: u32 = 0x0000_0000;
const CPUID_FN_MAX_EXTENDED: u32 = 0x8000_0000;
const CPUID_FN_CACHE_TOPOLOGY: u32 = 0x8000_001D;
const CPUID_FN_PROCESSOR_TOPOLOGY: u32 = 0x8000_001E;
const CPUID_FN_EXTENDED_CPU_TOPOLOGY: u32 = 0x8000_0026;

#[derive(Debug)]
struct CacheInfo {
    level: u8,
    cache_type: &'static str,
    size_kb: u32,
    line_size: u16,
    partitions: u16,
    associativity: u16,
    sets: u32,
    shared_by_cores: u16,
    fully_associative: bool,
}

#[derive(Debug)]
struct TopologyInfo {
    apic_id: u32,
    compute_unit_id: u8,
    cores_per_compute_unit: u8,
    node_id: u8,
    nodes_per_processor: u8,
}

#[derive(Debug)]
struct CoreInfo {
    core_type: u8,
    native_model_id: u8,
    efficiency_ranking: Option<u8>,
}

#[derive(Debug)]
struct ExtendedTopologyLevel {
    level_type: u8,
    mask_width: u8,
    num_logical_processors: u16,
    extended_apic_id: u32,
    asymmetric_topology: bool,
    heterogeneous_cores: bool,
    core_info: Option<CoreInfo>,
}

fn get_cache_type(cache_type: u32) -> &'static str {
    match cache_type {
        0 => "Null",
        1 => "Data Cache",
        2 => "Instruction Cache",
        3 => "Unified Cache",
        _ => "Unknown",
    }
}

fn max_extended_leaf() -> u32 {
    unsafe { __get_cpuid_max(CPUID_FN_MAX_EXTENDED).0 }
}

fn cpuid_with_ecx(leaf: u32, sub_leaf: u32) -> (u32, u32, u32, u32) {
    let r = unsafe { __cpuid_count(leaf, sub_leaf) };
    (r.eax, r.ebx, r.ecx, r.edx)
}

fn query_cache_topology() -> Vec<CacheInfo> {
    let mut caches = Vec::new();
    let mut ecx_value = 0u32;

    if max_extended_leaf() < CPUID_FN_CACHE_TOPOLOGY {
        println!("Extended CPUID function 8000_001D not supported");
        return caches;
    }

    loop {
        // Fn8000_001D EAX: Cache Topology (per sub-leaf)
        //  31        26 25      14 13:10  9    8  7:5   4:0
        // +----------+-----------+------+----+--+-----+-----+
        // | Reserved | SharedBy  | Rsvd | FA |SI|Level|Type |
        // +----------+-----------+------+----+--+-----+-----+
        //
        // Fn8000_001D EBX:
        //  31          22 21       12 11        0
        // +-------------+----------+-----------+
        // | Assoc (-1)  | Parts(-1)| LineSize-1|
        // +-------------+----------+-----------+
        //
        // Fn8000_001D ECX: NumSets - 1
        let (eax, ebx, ecx, _edx) = cpuid_with_ecx(CPUID_FN_CACHE_TOPOLOGY, ecx_value);

        let cache_type = eax & 0x1F;
        if cache_type == 0 {
            break; // No more cache levels
        }

        let level = ((eax >> 5) & 0x7) as u8;
        let fully_assoc = ((eax >> 9) & 0x1) != 0;
        let shared_by = (((eax >> 14) & 0xFFF) + 1) as u16;

        let line_size = ((ebx & 0xFFF) + 1) as u16;
        let partitions = (((ebx >> 12) & 0x3FF) + 1) as u16;
        let associativity = (((ebx >> 22) & 0x3FF) + 1) as u16;

        let sets = ecx + 1;

        let size_kb = (line_size as u32 * partitions as u32 * associativity as u32 * sets) / 1024;

        caches.push(CacheInfo {
            level,
            cache_type: get_cache_type(cache_type),
            size_kb,
            line_size,
            partitions,
            associativity,
            sets,
            shared_by_cores: shared_by,
            fully_associative: fully_assoc,
        });

        ecx_value += 1;
    }

    caches
}

fn query_processor_topology() -> Option<TopologyInfo> {
    if max_extended_leaf() < CPUID_FN_PROCESSOR_TOPOLOGY {
        return None;
    }

    // Fn8000_001E EAX: ExtendedApicId
    //  31                              0
    // +--------------------------------+
    // |        ExtendedApicId          |
    // +--------------------------------+
    //
    // Fn8000_001E EBX:
    //  31:16     15:8          7:0
    // +---------+-------------+--------+
    // |Reserved |CoresPerCU-1 |  CUID  |
    // +---------+-------------+--------+
    //
    // Fn8000_001E ECX:
    //  31:11     10:8          7:0
    // +---------+-------------+--------+
    // |Reserved |NodesPer-1   | NodeId |
    // +---------+-------------+--------+
    let (eax, ebx, ecx, _edx) = cpuid_with_ecx(CPUID_FN_PROCESSOR_TOPOLOGY, 0);

    let apic_id = eax;
    let compute_unit_id = (ebx & 0xFF) as u8;
    let cores_per_compute_unit = (((ebx >> 8) & 0xFF) + 1) as u8;
    let node_id = (ecx & 0xFF) as u8;
    let nodes_per_processor = (((ecx >> 8) & 0x7) + 1) as u8;

    Some(TopologyInfo {
        apic_id,
        compute_unit_id,
        cores_per_compute_unit,
        node_id,
        nodes_per_processor,
    })
}

fn check_extended_topology_support() -> bool {
    max_extended_leaf() >= CPUID_FN_EXTENDED_CPU_TOPOLOGY
}

fn get_level_type_name(level_type: u8) -> &'static str {
    match level_type {
        1 => "Core",
        2 => "Complex",
        3 => "Die",
        4 => "Socket",
        _ => "Reserved",
    }
}

fn query_extended_topology() -> Vec<ExtendedTopologyLevel> {
    let mut levels = Vec::new();

    if !check_extended_topology_support() {
        return levels;
    }

    // Fn8000_0026 EAX:
    //  31  30  29  28              5 4       0
    // +---+---+---+----------------+---------+
    // |AT |HC |ER |   Reserved     |MaskWidth|
    // +---+---+---+----------------+---------+
    //  AT = AsymmetricTopology, HC = HeterogeneousCores, ER = EfficiencyRankingAvail
    //
    // Fn8000_0026 EBX:
    //  31:28    27:24     23:16         15:0
    // +--------+---------+-------------+----------+
    // |CoreType|NatModId |PwrEffRanking|NumLogProc|
    // +--------+---------+-------------+----------+
    //  CoreType, NatModId, PwrEffRanking only valid when LevelType = Core (1)
    //
    // Fn8000_0026 ECX:
    //  31:16      15:8       7:0
    // +----------+----------+--------+
    // | Reserved |LevelType |InputECX|
    // +----------+----------+--------+
    //  LevelType: 1=Core, 2=Complex, 3=Die, 4=Socket
    //
    // Fn8000_0026 EDX: ExtendedApicId [31:0]
    let mut ecx_value = 0u32;
    loop {
        let (eax, ebx, ecx, edx) = cpuid_with_ecx(CPUID_FN_EXTENDED_CPU_TOPOLOGY, ecx_value);

        let level_type = ((ecx >> 8) & 0xFF) as u8;
        if level_type == 0 {
            break;
        }

        let core_info = if level_type == 1 {
            let efficiency_ranking_available = (eax >> 29) & 1 != 0;
            Some(CoreInfo {
                core_type: ((ebx >> 28) & 0xF) as u8,
                native_model_id: ((ebx >> 24) & 0xF) as u8,
                efficiency_ranking: if efficiency_ranking_available {
                    Some(((ebx >> 16) & 0xFF) as u8)
                } else {
                    None
                },
            })
        } else {
            None
        };

        levels.push(ExtendedTopologyLevel {
            level_type,
            mask_width: (eax & 0x1F) as u8,
            num_logical_processors: (ebx & 0xFFFF) as u16,
            extended_apic_id: edx,
            asymmetric_topology: (eax >> 31) & 1 != 0,
            heterogeneous_cores: (eax >> 30) & 1 != 0,
            core_info,
        });

        ecx_value += 1;
    }

    levels
}

fn main() {
    println!("=== AMD CPU Cache and Topology Information ===\n");

    // Check CPU vendor
    unsafe {
        let vendor = __cpuid(CPUID_FN_BASIC);
        let vendor_string = format!(
            "{}{}{}",
            std::str::from_utf8(&vendor.ebx.to_le_bytes()).unwrap_or(""),
            std::str::from_utf8(&vendor.edx.to_le_bytes()).unwrap_or(""),
            std::str::from_utf8(&vendor.ecx.to_le_bytes()).unwrap_or("")
        );
        println!("CPU Vendor: {}", vendor_string);

        if !vendor_string.contains("AMD") {
            println!("Warning: This program is designed for AMD processors.");
            println!("Some features may not work correctly on other vendors.\n");
        }
    }

    // Query cache topology
    println!("\n--- Cache Topology (CPUID 8000_001D) ---");
    let caches = query_cache_topology();

    if caches.is_empty() {
        println!("No cache information available or not supported.");
    } else {
        for cache in &caches {
            println!("\nL{} {}:", cache.level, cache.cache_type);
            println!("  Size: {} KB", cache.size_kb);
            println!("  Line Size: {} bytes", cache.line_size);
            println!("  Partitions: {}", cache.partitions);
            println!("  Associativity: {}{}",
                     cache.associativity,
                     if cache.fully_associative { " (Fully Associative)" } else { "-way" }
            );
            println!("  Sets: {}", cache.sets);
            println!("  Shared by {} logical processors", cache.shared_by_cores);
        }
    }

    // Query processor topology
    println!("\n--- Processor Topology (CPUID 8000_001E) ---");
    if let Some(topo) = query_processor_topology() {
        println!("APIC ID: {}", topo.apic_id);
        println!("Compute Unit ID: {}", topo.compute_unit_id);
        println!("Cores per Compute Unit: {}", topo.cores_per_compute_unit);
        println!("Node ID: {}", topo.node_id);
        println!("Nodes per Processor: {}", topo.nodes_per_processor);
    } else {
        println!("Processor topology information not available.");
    }

    // Query extended topology
    println!("\n--- Extended CPU Topology (CPUID 8000_0026) ---");
    let ext_topo = query_extended_topology();

    if ext_topo.is_empty() {
        println!("Extended CPU topology not available or not supported.");
    } else {
        println!("Extended APIC ID: {}", ext_topo[0].extended_apic_id);
        for level in &ext_topo {
            let name = get_level_type_name(level.level_type);
            println!("\n  {} (type {}):", name, level.level_type);
            println!("    Logical Processors: {}", level.num_logical_processors);
            println!("    APIC ID Mask Width: {} bits", level.mask_width);
            if level.asymmetric_topology {
                println!("    Asymmetric Topology: yes");
            }
            if level.heterogeneous_cores {
                println!("    Heterogeneous Cores: yes");
            }
            if let Some(core) = &level.core_info {
                println!("    Core Type: {}", core.core_type);
                println!("    Native Model ID: {}", core.native_model_id);
                if let Some(ranking) = core.efficiency_ranking {
                    println!("    Power Efficiency Ranking: {}", ranking);
                }
            }
        }
    }

    println!("\n=== End of Report ===");
}