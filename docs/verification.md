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
