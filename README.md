# Onshape Login

Standalone Windows Rust application for local OAuth authorization. No Python runtime, credentials, private CAD files or account data are included. MIT licensed.

## Usage (after review and acceptance)

Register a **Connected Desktop App** in Onshape Developer settings with redirect URI `http://localhost:8765` and only read-document/read-profile permissions. Enter the Client ID and Client Secret in the application, then select Sign in. Authorize in your own browser. Refresh renews the token and replaces the locally encrypted grant. Only a temporary access token may be copied to the private CAD repository secret `DUTCHMAN_ONSHAPE_BEARER_TOKEN`. Never transfer the client secret or refresh token to GitHub or chat. Clipboard history may retain secrets; disable synchronization and clear clipboard history after use.

The source is public; the separate CAD retrieval repository must be private before storing any tokens. Forget deletes local storage, not the Onshape authorization. Revoke authorization in Onshape when necessary.

## Build and verification

`cargo test` and `cargo build --release` on Windows. The CI artifact contains a single unsigned `OnshapeLogin.exe` and SHA-256 text file. Linux runs protocol tests without the GUI. The first dependency resolution is a bootstrap; record Cargo.lock before a reviewed release. Actual authorization, private fetch, executable launch on a user PC and independent malware acceptance are separate gates.

Onshape OAuth documentation: https://onshape-public.github.io/docs/auth/oauth/
