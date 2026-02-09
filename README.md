# cpu_topology

A tool that reads AMD CPU cache and topology information directly via CPUID instructions. No crate dependencies — uses `std::arch` intrinsics and glibc FFI for CPU affinity.

## CPUID leaves queried

| Leaf | Description |
|------|-------------|
| `8000_001D` | Cache topology — level, size, associativity, line size, sharing |
| `8000_001E` | Processor topology — APIC ID, compute unit, node |
| `8000_0026` | Extended CPU topology — core/complex/die/socket hierarchy, heterogeneous core info |

## Building and running

```
cargo run
```

Pin to a specific logical CPU with `--core`:

```
cargo run -- --core 0
```

Requires an AMD processor. The program will warn on other vendors and some leaves may not be available on older AMD parts.

## Example output

```
=== AMD CPU Cache and Topology Information ===

Running on logical CPU: 0
CPU Vendor: AuthenticAMD

--- Cache Topology ---

L1 Data Cache:
  Size: 32 KB
  Line Size: 64 bytes
  Partitions: 1
  Associativity: 8-way
  Sets: 64
  Shared by 2 logical processors

L1 Instruction Cache:
  Size: 32 KB
  Line Size: 64 bytes
  Partitions: 1
  Associativity: 8-way
  Sets: 64
  Shared by 2 logical processors

L2 Unified Cache:
  Size: 1024 KB
  Line Size: 64 bytes
  Partitions: 1
  Associativity: 8-way
  Sets: 2048
  Shared by 2 logical processors

L3 Unified Cache:
  Size: 32768 KB
  Line Size: 64 bytes
  Partitions: 1
  Associativity: 16-way
  Sets: 32768
  Shared by 16 logical processors

--- Processor Topology ---
APIC ID: 0
Compute Unit ID: 0
Cores per Compute Unit: 2
Node ID: 0
Nodes per Processor: 1

--- Extended CPU Topology ---
Extended APIC ID: 0

  Core (type 1):
    Logical Processors: 2
    APIC ID Mask Width: 1 bits
    Core Type: 0
    Native Model ID: 0

  Complex (type 2):
    Logical Processors: 16
    APIC ID Mask Width: 4 bits

  Die (type 3):
    Logical Processors: 16
    APIC ID Mask Width: 4 bits

  Socket (type 4):
    Logical Processors: 32
    APIC ID Mask Width: 5 bits

=== End of Report ===
```

## References

- [AMD64 Architecture Programmer's Manual, Volume 3: Appendix E](https://www.amd.com/en/search/documentation/hub.html) — CPUID leaf specifications