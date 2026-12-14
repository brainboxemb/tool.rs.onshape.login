# Verification and security review

The initial Rust executable is a separate public source project. No OAuth secrets are accepted by CI. The documented Onshape desktop protocol uses a localhost redirect, HTTPS token exchange, and rotating refresh tokens. The source uses the documented endpoints and a random, validated state. The live authorization and app registration are still open. Source: https://onshape-public.github.io/docs/auth/oauth/

## Review changes

- Cancel window close while authorization or refresh is in flight, avoiding avoidable loss of the replacement refresh token.
- Invalidate the previous access-token session when application credentials are edited or a new operation starts.
- Bound token-response size and clear the temporary response buffer on drop.
- Launch the actual release executable in an isolated three-frame eframe smoke-test mode before packaging. The mode cannot access real credentials or open a browser.

Remaining security acceptance: exact locked dependency set and dependency review, unsigned executable provenance, independent malware scan, user PC launch, live OAuth and private fetch. An executable build or a GUI launch is not a malware verdict. Do not instruct users to bypass security warnings. Automatic GitHub secret transfer is not part of this change.

The smoke check tests GUI startup/render/exit; it does not exercise the live OAuth form. Windows DPAPI rotation and the real loopback protocol are covered by separate automated tests.

The first GUI smoke run (49338433558) compiled successfully but exited with code 1. The Windows GUI subsystem hid the underlying startup error. The smoke mode now reports its error to a credential-free CI file; the check remains mandatory. Do not treat compilation alone as a successful GUI test.

## Renderer correction

CI 49339832670 identified the exact startup error: `OpenGL(PainterError("egui_glow requires opengl 2.0+. "))`. All six Windows tests passed and release compilation succeeded, but GUI startup failed. The Windows runner does not offer a sufficient OpenGL context. The application and smoke test now use the same eframe WGPU renderer, which supports the Windows Direct3D backend, rather than OpenGL. This is a product renderer change, not a bypass of the smoke test. Both still use the same one-executable packaging and no additional installer. The Windows tests now run in the release profile so the dependency build is shared with the EXE. The next CI must verify startup and rendering; user-PC acceptance remains separate.

## Direct3D feature correction

CI 49340587547 passes the six Windows tests and release compilation but fails GUI startup with `Wgpu(NoSuitableAdapterFound("request_adapters returned None"))`. The WGPU renderer change did not explicitly enable the Direct3D backend. The wgpu 24 feature manifest and upstream egui issue #4885 document that `dx12` is disabled when default features are omitted. Pin the already-resolved wgpu 24.0.5 with explicit `dx12`, select Direct3D/Vulkan in both production and smoke mode, and verify feature resolution in Windows CI before compilation. This is a likely explanation, not a proven fix until the GUI smoke passes. No skip or continue-on-error is introduced.

References: https://github.com/emilk/egui/issues/4885 and https://docs.rs/crate/wgpu/24.0.3/source/Cargo.toml.orig

## Return to OpenGL with the established Remote test setup

The maintainer requested reuse of CBPF Remote's proven Windows GUI test setup rather than switching product renderers for a hosted runner. Restore eframe Glow and remove WGPU/Direct3D-specific dependencies and checks. Reuse the Mesa llvmpipe archive URL and SHA-256 from `brainboxemb/tool.rs.cbpf.remote` MAIN `ci.yml`, and the temporary copied-executable procedure from `modules/verification/src/cbpf_remote_verification/gui.py`. The exact release executable is copied and its hash checked before and after the test. The software OpenGL DLL is test-only; the test directory is removed before packaging. The GUI must report at least three frames and exit successfully. No test skip or alternate product binary. The actual user PC must provide OpenGL 2.0 or later. A successful CI test does not verify its graphics driver, live OAuth or malware acceptance.
