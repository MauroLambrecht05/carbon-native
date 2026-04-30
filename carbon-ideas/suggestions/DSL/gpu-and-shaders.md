# GPU and Shader DSLs

> Webview-based frameworks have a natural GPU story now that WebGPU has shipped — the same `wgpu` runtime that backs the browser also runs natively in Rust. The question is which shader DSL to author in, and whether to expose a GPU-compute escape hatch for image/effect/ML workloads. WGSL is the obvious default; the rest is for users who go off the happy path.

## WGSL
**What it is:** WebGPU's shader language; secure-by-design.
**Superpower:** Cross-vendor portability; `naga` toolchain compiles to SPIR-V/MSL/HLSL/GLSL. Aligns with the webview's natural GPU API.
**Where it plugs in:** Default shader DSL. Use through `wgpu` natively; the same shaders run in the webview's WebGPU.
**Maturity:** Stable spec; broad browser support 2024-2025.
**Home:** https://www.w3.org/TR/WGSL/

## Slang
**What it is:** Modern shader language with generics, modules, autodiff.
**Superpower:** Generics without specialization explosion; differentiable shaders for neural graphics; targets SPIR-V/DXIL/Metal/CUDA/CPU.
**Where it plugs in:** Best-in-class shader DSL for advanced rendering — neural graphics, complex material systems, when WGSL's simplicity becomes a ceiling.
**Maturity:** Khronos-adopted (2024); production at NVIDIA.
**Home:** https://shader-slang.com

## GLSL / HLSL
**What it is:** Established shader languages (Vulkan/OpenGL / DirectX).
**Superpower:** Battle-tested compilers (DXC, glslang); HLSL SM 6.6+ has wave intrinsics, mesh shaders.
**Where it plugs in:** Use only via cross-compilation if you target older platforms; otherwise WGSL is the equivalent abstraction with better portability.
**Maturity:** Industrial.
**Home:** https://www.khronos.org/opengl/wiki/OpenGL_Shading_Language ; https://learn.microsoft.com/windows/win32/direct3dhlsl/

## Rust-GPU
**What it is:** Write GPU shaders in Rust, compile to SPIR-V.
**Superpower:** Share types/code between CPU and GPU; Embark Studios uses it.
**Where it plugs in:** Natural fit if the framework is Rust-based and shader code is non-trivial — reduces context-switch tax for plugin authors.
**Maturity:** 0.x; usable but rough.
**Home:** https://github.com/Rust-GPU/rust-gpu

## CUDA
**What it is:** NVIDIA GPU compute language with unmatched ecosystem.
**Superpower:** Direct access to tensor cores, warp-level primitives, async copy; cuBLAS/cuDNN are the matmul/conv perf ceiling.
**Where it plugs in:** Optional NVIDIA-only backend for heavy GPU compute. Skip in cross-vendor contexts.
**Maturity:** Industry standard.
**Home:** https://developer.nvidia.com/cuda-toolkit

## Halide
**What it is:** Image/array pipeline DSL with separated algorithm + schedule.
**Superpower:** Same algorithm, swap schedules to retarget CPU SIMD/GPU/Hexagon DSP. Powers Adobe Photoshop and Google Pixel cameras.
**Where it plugs in:** Image filters, SVG rasterization, blur effects — anywhere stencil pipelines dominate.
**Maturity:** Production (Google, Adobe).
**Home:** https://halide-lang.org

## Triton (OpenAI)
**What it is:** Python DSL for GPU kernels with block-level abstraction.
**Superpower:** FlashAttention written in Triton matches hand-tuned CUDA; auto-handles shared memory and coalescing.
**Where it plugs in:** Niche unless the framework ships ML; great escape hatch for custom kernels.
**Maturity:** Production at OpenAI/Meta.
**Home:** https://triton-lang.org

## Futhark
**What it is:** Functional data-parallel language compiling to GPU.
**Superpower:** Whole-program fusion + flattening of nested parallelism; matches hand-written CUDA on many problems while being purely functional.
**Where it plugs in:** Batch image/data processing modules where authoring purity beats raw control.
**Maturity:** Stable.
**Home:** https://futhark-lang.org

## ISPC (Intel SPMD Program Compiler)
**What it is:** SPMD-on-SIMD — write scalar-looking code, compile to AVX-512.
**Superpower:** 4-8x over auto-vectorized C; powers Embree (Intel ray tracer), UE5 Nanite culling.
**Where it plugs in:** *CPU*-side hot paths — image compositing, layout, hit-testing. The "10x SIMD" escape hatch when you don't want to write intrinsics.
**Maturity:** Production, Intel-supported.
**Home:** https://ispc.github.io

## TVM
**What it is:** ML compiler with auto-tuning across hardware (Apache TVM).
**Superpower:** AutoTVM/Ansor search schedule space; deploys to WebGPU, Vulkan, Metal, CUDA.
**Where it plugs in:** On-device ML inference, especially with WebGPU backend that aligns with the webview.
**Maturity:** Apache top-level project.
**Home:** https://tvm.apache.org

## MLIR
**What it is:** Multi-level IR framework for building compilers/DSLs.
**Superpower:** Reusable dialects (Linalg, Affine, GPU, SPIRV); used by Mojo, Triton, IREE, TensorFlow.
**Where it plugs in:** If the framework grows its own DSL (layout, animation, reactive query), MLIR is the modern toolkit instead of a tree-walker.
**Maturity:** LLVM project, production.
**Home:** https://mlir.llvm.org

## SYCL
**What it is:** Single-source C++ for cross-vendor GPU/CPU/FPGA compute.
**Superpower:** Near-CUDA perf via Intel oneAPI / AdaptiveCpp; runs on NVIDIA, AMD, Intel.
**Where it plugs in:** Cross-platform compute when CUDA-lock is unacceptable. Less idiomatic in a Rust framework than WGSL compute or Halide.
**Maturity:** Mature; ascending as OpenCL declines.
**Home:** https://www.khronos.org/sycl/

## Recommendation for this framework

**WGSL is the unambiguous default** because the webview already speaks it through WebGPU and `wgpu` runs the same shaders natively. One shader source compiles into the right thing on every platform via `naga`. Don't add HLSL or GLSL unless you're forced to ship on a pre-WebGPU platform; the wins from native HLSL features rarely justify the maintenance ratio in a cross-platform framework.

**For GPU compute beyond shaders, the answer depends on what you're computing.** If it's image processing or stencil-shaped work, **Halide** is the right pick — schedule-vs-algorithm separation lets you tune for CPU SIMD or GPU from one source, and Adobe and Google have proven it works at scale. If it's ML inference, **TVM** with WebGPU backend keeps you in the webview ecosystem; **Triton** is the escape hatch for hand-tuned kernels.

**Don't sleep on ISPC for CPU SIMD.** Image compositing, layout calculation, hit-testing — these are CPU-side hot paths in any UI framework, and ISPC's SPMD-on-SIMD model gives you 4-8x over auto-vectorized C without writing intrinsics. Expose it as an internal optimization in framework code, not as a user-facing DSL.

**Slang is a "graduate to" pick.** When the framework grows neural-graphics or differentiable-rendering features, Slang's autodiff and module system make WGSL feel cramped. Until then, WGSL is friendlier and the cross-compilation story is already solved.

**Rust-GPU is interesting but not yet ready.** The CPU/GPU type-sharing story is genuinely valuable in a Rust framework, but the rough edges still bite. Watch it; revisit in a year.

Skip CUDA (NVIDIA-only) and SYCL (no idiomatic Rust story); both make sense in HPC settings and not in desktop frameworks. **MLIR** is the right substrate *if* you build your own DSL (animation timelines, reactive query language) — Mojo, Triton, IREE, and TVM all bet on it, and rolling your own tree-walker is rarely worth the savings.
