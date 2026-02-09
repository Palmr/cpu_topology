use std::fmt;

#[cfg(target_arch = "x86_64")]
use std::arch::x86_64::{__cpuid_count, __get_cpuid_max};

#[cfg(target_arch = "x86")]
use std::arch::x86::{__cpuid_count, __get_cpuid_max};

// AMD CPUID function numbers (APM Vol. 3, Appendix E)
const CPUID_FN_BASIC: u32 = 0x0000_0000;
const CPUID_FN_CACHE_TOPOLOGY: u32 = 0x8000_001D;
const CPUID_FN_PROCESSOR_TOPOLOGY: u32 = 0x8000_001E;
const CPUID_FN_EXTENDED_CPU_TOPOLOGY: u32 = 0x8000_0026;

#[derive(Debug, PartialEq)]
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

#[derive(Debug, PartialEq)]
struct TopologyInfo {
    apic_id: u32,
    compute_unit_id: u8,
    cores_per_compute_unit: u8,
    node_id: u8,
    nodes_per_processor: u8,
}

#[derive(Debug, PartialEq)]
struct CoreInfo {
    core_type: u8,
    native_model_id: u8,
    efficiency_ranking: Option<u8>,
}

#[derive(Debug, PartialEq)]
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

fn get_level_type_name(level_type: u8) -> &'static str {
    match level_type {
        1 => "Core",
        2 => "Complex",
        3 => "Die",
        4 => "Socket",
        _ => "Reserved",
    }
}

impl fmt::Display for CacheInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "L{} {}:", self.level, self.cache_type)?;
        writeln!(f, "  Size: {} KB", self.size_kb)?;
        writeln!(f, "  Line Size: {} bytes", self.line_size)?;
        writeln!(f, "  Partitions: {}", self.partitions)?;
        writeln!(f, "  Associativity: {}{}",
            self.associativity,
            if self.fully_associative { " (Fully Associative)" } else { "-way" }
        )?;
        writeln!(f, "  Sets: {}", self.sets)?;
        write!(f, "  Shared by {} logical processors", self.shared_by_cores)
    }
}

impl fmt::Display for TopologyInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "APIC ID: {}", self.apic_id)?;
        writeln!(f, "Compute Unit ID: {}", self.compute_unit_id)?;
        writeln!(f, "Cores per Compute Unit: {}", self.cores_per_compute_unit)?;
        writeln!(f, "Node ID: {}", self.node_id)?;
        write!(f, "Nodes per Processor: {}", self.nodes_per_processor)
    }
}

impl fmt::Display for ExtendedTopologyLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = get_level_type_name(self.level_type);
        writeln!(f, "  {} (type {}):", name, self.level_type)?;
        writeln!(f, "    Logical Processors: {}", self.num_logical_processors)?;
        write!(f, "    APIC ID Mask Width: {} bits", self.mask_width)?;
        if self.asymmetric_topology {
            write!(f, "\n    Asymmetric Topology: yes")?;
        }
        if self.heterogeneous_cores {
            write!(f, "\n    Heterogeneous Cores: yes")?;
        }
        if let Some(core) = &self.core_info {
            write!(f, "\n    Core Type: {}", core.core_type)?;
            write!(f, "\n    Native Model ID: {}", core.native_model_id)?;
            if let Some(ranking) = core.efficiency_ranking {
                write!(f, "\n    Power Efficiency Ranking: {}", ranking)?;
            }
        }
        Ok(())
    }
}

fn max_extended_leaf() -> u32 {
    unsafe { __get_cpuid_max(0x8000_0000).0 }
}

fn cpuid_with_ecx(leaf: u32, sub_leaf: u32) -> (u32, u32, u32, u32) {
    let r = unsafe { __cpuid_count(leaf, sub_leaf) };
    (r.eax, r.ebx, r.ecx, r.edx)
}

impl CacheInfo {
    /// Parse cache info from raw CPUID Fn8000_001D register values.
    ///
    /// Returns `None` if `cache_type` (EAX\[4:0\]) is 0 (no more cache levels).
    ///
    /// ```text
    /// EAX:
    ///  31        26 25      14 13:10  9    8  7:5   4:0
    /// +----------+-----------+------+----+--+-----+-----+
    /// | Reserved | SharedBy  | Rsvd | FA |SI|Level|Type |
    /// +----------+-----------+------+----+--+-----+-----+
    ///
    /// EBX:
    ///  31          22 21       12 11        0
    /// +-------------+----------+-----------+
    /// | Assoc (-1)  | Parts(-1)| LineSize-1|
    /// +-------------+----------+-----------+
    ///
    /// ECX: NumSets - 1
    /// ```
    fn from_raw(eax: u32, ebx: u32, ecx: u32) -> Option<Self> {
        let cache_type = eax & 0x1F;
        if cache_type == 0 {
            return None;
        }

        let level = ((eax >> 5) & 0x7) as u8;
        let fully_assoc = ((eax >> 9) & 0x1) != 0;
        let shared_by = (((eax >> 14) & 0xFFF) + 1) as u16;

        let line_size = ((ebx & 0xFFF) + 1) as u16;
        let partitions = (((ebx >> 12) & 0x3FF) + 1) as u16;
        let associativity = (((ebx >> 22) & 0x3FF) + 1) as u16;

        let sets = ecx + 1;
        let size_kb = (line_size as u32 * partitions as u32 * associativity as u32 * sets) / 1024;

        Some(CacheInfo {
            level,
            cache_type: get_cache_type(cache_type),
            size_kb,
            line_size,
            partitions,
            associativity,
            sets,
            shared_by_cores: shared_by,
            fully_associative: fully_assoc,
        })
    }
}

impl TopologyInfo {
    /// Parse processor topology from raw CPUID Fn8000_001E register values.
    ///
    /// ```text
    /// EAX: ExtendedApicId [31:0]
    ///
    /// EBX:
    ///  31:16     15:8          7:0
    /// +---------+-------------+--------+
    /// |Reserved |CoresPerCU-1 |  CUID  |
    /// +---------+-------------+--------+
    ///
    /// ECX:
    ///  31:11     10:8          7:0
    /// +---------+-------------+--------+
    /// |Reserved |NodesPer-1   | NodeId |
    /// +---------+-------------+--------+
    /// ```
    fn from_raw(eax: u32, ebx: u32, ecx: u32) -> Self {
        TopologyInfo {
            apic_id: eax,
            compute_unit_id: (ebx & 0xFF) as u8,
            cores_per_compute_unit: (((ebx >> 8) & 0xFF) + 1) as u8,
            node_id: (ecx & 0xFF) as u8,
            nodes_per_processor: (((ecx >> 8) & 0x7) + 1) as u8,
        }
    }
}

impl ExtendedTopologyLevel {
    /// Parse extended topology level from raw CPUID Fn8000_0026 register values.
    ///
    /// Returns `None` if `LevelType` (ECX\[15:8\]) is 0 (end of topology levels).
    ///
    /// ```text
    /// EAX:
    ///  31  30  29  28              5 4       0
    /// +---+---+---+----------------+---------+
    /// |AT |HC |ER |   Reserved     |MaskWidth|
    /// +---+---+---+----------------+---------+
    ///  AT = AsymmetricTopology, HC = HeterogeneousCores, ER = EfficiencyRankingAvail
    ///
    /// EBX:
    ///  31:28    27:24     23:16         15:0
    /// +--------+---------+-------------+----------+
    /// |CoreType|NatModId |PwrEffRanking|NumLogProc|
    /// +--------+---------+-------------+----------+
    ///  CoreType, NatModId, PwrEffRanking only valid when LevelType = Core (1)
    ///
    /// ECX:
    ///  31:16      15:8       7:0
    /// +----------+----------+--------+
    /// | Reserved |LevelType |InputECX|
    /// +----------+----------+--------+
    ///  LevelType: 1=Core, 2=Complex, 3=Die, 4=Socket
    ///
    /// EDX: ExtendedApicId [31:0]
    /// ```
    fn from_raw(eax: u32, ebx: u32, ecx: u32, edx: u32) -> Option<Self> {
        let level_type = ((ecx >> 8) & 0xFF) as u8;
        if level_type == 0 {
            return None;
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

        Some(ExtendedTopologyLevel {
            level_type,
            mask_width: (eax & 0x1F) as u8,
            num_logical_processors: (ebx & 0xFFFF) as u16,
            extended_apic_id: edx,
            asymmetric_topology: (eax >> 31) & 1 != 0,
            heterogeneous_cores: (eax >> 30) & 1 != 0,
            core_info,
        })
    }
}

fn query_vendor_string() -> String {
    let (_, ebx, ecx, edx) = cpuid_with_ecx(CPUID_FN_BASIC, 0);
    format!(
        "{}{}{}",
        std::str::from_utf8(&ebx.to_le_bytes()).unwrap_or(""),
        std::str::from_utf8(&edx.to_le_bytes()).unwrap_or(""),
        std::str::from_utf8(&ecx.to_le_bytes()).unwrap_or("")
    )
}

fn query_cache_topology() -> Vec<CacheInfo> {
    let mut caches = Vec::new();

    if max_extended_leaf() < CPUID_FN_CACHE_TOPOLOGY {
        return caches;
    }

    for ecx_value in 0.. {
        let (eax, ebx, ecx, _edx) = cpuid_with_ecx(CPUID_FN_CACHE_TOPOLOGY, ecx_value);
        match CacheInfo::from_raw(eax, ebx, ecx) {
            Some(info) => caches.push(info),
            None => break,
        }
    }

    caches
}

fn query_processor_topology() -> Option<TopologyInfo> {
    if max_extended_leaf() < CPUID_FN_PROCESSOR_TOPOLOGY {
        return None;
    }

    let (eax, ebx, ecx, _edx) = cpuid_with_ecx(CPUID_FN_PROCESSOR_TOPOLOGY, 0);
    Some(TopologyInfo::from_raw(eax, ebx, ecx))
}

fn query_extended_topology() -> Vec<ExtendedTopologyLevel> {
    let mut levels = Vec::new();

    if max_extended_leaf() < CPUID_FN_EXTENDED_CPU_TOPOLOGY {
        return levels;
    }

    for ecx_value in 0.. {
        let (eax, ebx, ecx, edx) = cpuid_with_ecx(CPUID_FN_EXTENDED_CPU_TOPOLOGY, ecx_value);
        match ExtendedTopologyLevel::from_raw(eax, ebx, ecx, edx) {
            Some(level) => levels.push(level),
            None => break,
        }
    }

    levels
}

unsafe extern "C" {
    safe fn sched_getcpu() -> i32;
    unsafe fn sched_setaffinity(pid: i32, cpusetsize: usize, mask: *const u8) -> i32;
}

fn set_affinity(core: usize) {
    // CPU_SET is a bitmask — 1024 bits (128 bytes) on Linux
    let mut mask = [0u8; 128];
    mask[core / 8] = 1 << (core % 8);
    let ret = unsafe { sched_setaffinity(0, mask.len(), mask.as_ptr()) };
    if ret != 0 {
        eprintln!("Failed to set CPU affinity to core {}", core);
        std::process::exit(1);
    }
}

fn print_usage() {
    eprintln!("Usage: cpu_topology [--core N]");
    eprintln!();
    eprintln!("Reads AMD CPU cache and topology information via CPUID.");
    eprintln!();
    eprintln!("Options:");
    eprintln!("  --core N  Pin to logical CPU N before querying");
    eprintln!("  --help    Show this help message");
}

fn parse_args() -> Option<usize> {
    let args: Vec<String> = std::env::args().collect();
    let mut core = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" => {
                print_usage();
                std::process::exit(0);
            }
            "--core" => {
                if i + 1 >= args.len() {
                    eprintln!("--core requires a CPU number");
                    eprintln!();
                    print_usage();
                    std::process::exit(1);
                }
                i += 1;
                match args[i].parse::<usize>() {
                    Ok(n) => core = Some(n),
                    Err(_) => {
                        eprintln!("Invalid core number: {}", args[i]);
                        std::process::exit(1);
                    }
                }
            }
            arg if arg.starts_with('-') => {
                eprintln!("Unknown option: {arg}");
                eprintln!();
                print_usage();
                std::process::exit(1);
            }
            _ => {
                eprintln!("Unexpected argument: {}", args[i]);
                eprintln!();
                print_usage();
                std::process::exit(1);
            }
        }
        i += 1;
    }
    core
}

fn main() {
    if let Some(core) = parse_args() {
        set_affinity(core);
    }

    println!("=== AMD CPU Cache and Topology Information ===\n");

    let cpu = sched_getcpu();
    println!("Running on logical CPU: {}", cpu);

    let vendor = query_vendor_string();
    println!("CPU Vendor: {}", vendor);
    if !vendor.contains("AMD") {
        println!("Warning: This program is designed for AMD processors.");
        println!("Some features may not work correctly on other vendors.\n");
    }

    // Query cache topology
    println!("\n--- Cache Topology ---");
    let caches = query_cache_topology();
    if caches.is_empty() {
        println!("No cache information available or not supported.");
    } else {
        for cache in &caches {
            println!("\n{cache}");
        }
    }

    // Query processor topology
    println!("\n--- Processor Topology ---");
    match query_processor_topology() {
        Some(topo) => println!("{topo}"),
        None => println!("Processor topology information not available."),
    }

    // Query extended topology
    println!("\n--- Extended CPU Topology ---");
    let ext_topo = query_extended_topology();
    if ext_topo.is_empty() {
        println!("Extended CPU topology not available or not supported.");
    } else {
        println!("Extended APIC ID: {}", ext_topo[0].extended_apic_id);
        for level in &ext_topo {
            println!("\n{level}");
        }
    }

    println!("\n=== End of Report ===");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_l1_data_cache() {
        // Simulated Fn8000_001D for a 32KB L1 data cache:
        // EAX: type=1 (data), level=1, fully_assoc=0, shared_by=1 (2 logical processors)
        let eax = 1 | (1 << 5) | (1 << 14);
        // EBX: line_size=63 (+1=64), partitions=0 (+1=1), associativity=7 (+1=8)
        let ebx = 63 | (0 << 12) | (7 << 22);
        // ECX: sets=63 (+1=64)
        let ecx = 63;

        let cache = CacheInfo::from_raw(eax, ebx, ecx).unwrap();
        assert_eq!(cache.level, 1);
        assert_eq!(cache.cache_type, "Data Cache");
        assert_eq!(cache.line_size, 64);
        assert_eq!(cache.partitions, 1);
        assert_eq!(cache.associativity, 8);
        assert_eq!(cache.sets, 64);
        assert_eq!(cache.size_kb, 32);
        assert_eq!(cache.shared_by_cores, 2);
        assert!(!cache.fully_associative);
    }

    #[test]
    fn parse_l3_unified_cache() {
        // Simulated 32MB L3 unified cache, 16-way, fully associative, shared by 16
        let eax = 3 | (3 << 5) | (1 << 9) | (15 << 14);
        let ebx = 63 | (0 << 12) | (15 << 22);
        let ecx = 32767;

        let cache = CacheInfo::from_raw(eax, ebx, ecx).unwrap();
        assert_eq!(cache.level, 3);
        assert_eq!(cache.cache_type, "Unified Cache");
        assert_eq!(cache.size_kb, 32768);
        assert_eq!(cache.associativity, 16);
        assert_eq!(cache.shared_by_cores, 16);
        assert!(cache.fully_associative);
    }

    #[test]
    fn parse_cache_null_type_returns_none() {
        let cache = CacheInfo::from_raw(0, 0, 0);
        assert!(cache.is_none());
    }

    #[test]
    fn parse_processor_topology_basic() {
        // EAX: APIC ID = 10
        let eax = 10;
        // EBX: compute_unit_id=5, cores_per_cu=1 (+1=2)
        let ebx = 5 | (1 << 8);
        // ECX: node_id=0, nodes_per_processor=0 (+1=1)
        let ecx = 0;

        let topo = TopologyInfo::from_raw(eax, ebx, ecx);
        assert_eq!(topo.apic_id, 10);
        assert_eq!(topo.compute_unit_id, 5);
        assert_eq!(topo.cores_per_compute_unit, 2);
        assert_eq!(topo.node_id, 0);
        assert_eq!(topo.nodes_per_processor, 1);
    }

    #[test]
    fn parse_extended_topology_core_level() {
        // EAX: mask_width=1, efficiency_ranking_available=0
        let eax = 1;
        // EBX: num_log_proc=2, core_type=0, native_model_id=0
        let ebx = 2;
        // ECX: level_type=1 (Core), input_ecx=0
        let ecx = 1 << 8;
        // EDX: extended APIC ID = 5
        let edx = 5;

        let level = ExtendedTopologyLevel::from_raw(eax, ebx, ecx, edx).unwrap();
        assert_eq!(level.level_type, 1);
        assert_eq!(level.mask_width, 1);
        assert_eq!(level.num_logical_processors, 2);
        assert_eq!(level.extended_apic_id, 5);
        assert!(!level.asymmetric_topology);
        assert!(!level.heterogeneous_cores);
        let core = level.core_info.unwrap();
        assert_eq!(core.core_type, 0);
        assert_eq!(core.native_model_id, 0);
        assert!(core.efficiency_ranking.is_none());
    }

    #[test]
    fn parse_extended_topology_core_with_efficiency() {
        // EAX: mask_width=1, ER=1 (bit 29)
        let eax = 1 | (1 << 29);
        // EBX: num_log_proc=2, pwr_eff_ranking=42, core_type=2, native_model_id=3
        let ebx = 2 | (42 << 16) | (3 << 24) | (2 << 28);
        let ecx = 1 << 8;
        let edx = 7;

        let level = ExtendedTopologyLevel::from_raw(eax, ebx, ecx, edx).unwrap();
        let core = level.core_info.unwrap();
        assert_eq!(core.core_type, 2);
        assert_eq!(core.native_model_id, 3);
        assert_eq!(core.efficiency_ranking, Some(42));
    }

    #[test]
    fn parse_extended_topology_socket_level() {
        // Socket level — no core_info
        let eax = 5 | (1 << 31); // mask_width=5, asymmetric
        let ebx = 32; // 32 logical processors
        let ecx = 4 << 8; // level_type=4 (Socket)
        let edx = 7;

        let level = ExtendedTopologyLevel::from_raw(eax, ebx, ecx, edx).unwrap();
        assert_eq!(level.level_type, 4);
        assert_eq!(level.num_logical_processors, 32);
        assert_eq!(level.mask_width, 5);
        assert!(level.asymmetric_topology);
        assert!(!level.heterogeneous_cores);
        assert!(level.core_info.is_none());
    }

    #[test]
    fn parse_extended_topology_zero_level_type_returns_none() {
        let level = ExtendedTopologyLevel::from_raw(0, 0, 0, 0);
        assert!(level.is_none());
    }

    #[test]
    fn parse_extended_topology_heterogeneous() {
        // EAX: HC=1 (bit 30), AT=1 (bit 31), mask_width=4
        let eax = 4 | (1 << 30) | (1 << 31);
        let ebx = 16;
        let ecx = 2 << 8; // Complex
        let edx = 0;

        let level = ExtendedTopologyLevel::from_raw(eax, ebx, ecx, edx).unwrap();
        assert!(level.asymmetric_topology);
        assert!(level.heterogeneous_cores);
        assert!(level.core_info.is_none());
    }
}