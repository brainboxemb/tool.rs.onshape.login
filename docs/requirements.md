# Requirements and acceptance

| ID | Requirement | Evidence |
| --- | --- | --- |
| R01 | Standalone Windows Rust executable | Windows release build, no Python bundle |
| R02 | Local browser authorization and verified random state | Protocol and loopback tests |
| R03 | HTTPS exchange and rotating refresh | Response validation tests; live OAuth pending |
| R04 | Local current-user encrypted credentials | Windows DPAPI rotation and deletion test |
| R05 | No permanent credentials transferred to GitHub | Explicit temporary-token copy; source review |
| R06 | No credentials in public builds | CI has no Onshape secrets |
| R07 | No malware warning on intended Windows installation | Independent scan and user acceptance pending |

The initial implementation uses ordinary egui dark visuals. Remote palette integration, direct GitHub secret upload, code signing and live authorization are separate work. The initial Rust build is not yet a released credential-handling application. Locked dependency and compiler verification requires passing CI for the pinned revision.
