# Onshape Login

> [!WARNING]
> **Experimental — live Onshape integration is untested.** The Windows executable has been built and synthetic OAuth/DPAPI tests have passed, but real Onshape authorization, token refresh against Onshape, and end-to-end CAD retrieval have not been verified. The executable is unsigned; independent malware acceptance and use on the intended Windows PC remain open. Do not enter real credentials until the security review is complete.

Standalone Windows Rust application for local OAuth authorization. No Python runtime, credentials, private CAD files or account data are included. MIT licensed.

## Usage (after review and acceptance)

Register a **Connected Desktop App** in Onshape Developer settings with redirect URI `http://localhost:8765` and only read-document/read-profile permissions. Enter the Client ID and Client Secret in the application, then select Sign in. Authorize in your own browser. Refresh renews the token and replaces the locally encrypted grant. Only a temporary access token may be copied to the private CAD repository secret `ONSHAPE_OAUTH_ACCESS_TOKEN`. Never transfer the client secret or refresh token to GitHub or chat. Clipboard history may retain secrets; disable synchronization and clear clipboard history after use.

The source is public; the separate CAD retrieval repository must be private before storing any tokens. Forget deletes local storage, not the Onshape authorization. Revoke authorization in Onshape when necessary.

## GitHub credential handoff

After successful local authorization and review, copy only the temporary OAuth access token into the **private CAD retrieval repository**, under Settings → Secrets and variables → Actions → New repository secret.

| Repository secret | Value |
| --- | --- |
| `ONSHAPE_OAUTH_ACCESS_TOKEN` | Temporary Onshape OAuth access token |

This name is independent of the CAD conversion engine. The client secret and refresh token remain local; automatic GitHub secret upload and unattended refresh are not implemented. Refresh the token locally and replace the repository secret when needed.

## Build and verification

`cargo test --locked` and `cargo build --release --locked` on Windows. The Rust toolchain is pinned to 1.100.1. The CI artifact contains a single unsigned `OnshapeLogin.exe` and SHA-256 text file. Linux runs protocol tests without the GUI. The Windows application requires OpenGL 2.0 or later. Windows CI uses checksum-pinned Mesa software OpenGL in a temporary directory, tests a hash-identical copy of the release executable, and does not distribute the test driver. The dependency lock is checked in and enforced on both platforms. Actual authorization, private fetch, executable launch on a user PC and independent malware acceptance are separate gates.

Onshape OAuth documentation: https://onshape-public.github.io/docs/auth/oauth/
