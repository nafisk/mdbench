# Harbor v1 result projections

Adapted from [TornWrite by Mohan Ganesh](https://github.com/mohanganesh3/tornwrite/tree/8490e7c48aee0ae58bd36548ba59a6aee6054c38/results/claude-sonnet-5) under the [MIT license](LICENSE).
Each file is a reduced public projection. We retained job and trial identifiers,
trial counts, groups, task checksums, rewards and null exception records. We
removed local paths, runtime configuration, timing and agent data. The one
job-level retry has no mapping to a particular trial in these records.

Harbor's [job](https://raw.githubusercontent.com/harbor-framework/harbor/40e942491c849dadf9316b6e8ea66e7735ab33ad/src/harbor/models/job/result.py) and [trial](https://raw.githubusercontent.com/harbor-framework/harbor/40e942491c849dadf9316b6e8ea66e7735ab33ad/src/harbor/models/trial/result.py)
schemas define omitted versions as legacy v1. This applies only to result files.

## Original files and SHA-256 digests

- [result.json](https://raw.githubusercontent.com/mohanganesh3/tornwrite/8490e7c48aee0ae58bd36548ba59a6aee6054c38/results/claude-sonnet-5/result.json) `450a8dad26bc4551d07c08775818eb910b992d47c33d8b5110dd6c3452c0d307`
- [crash-safe-ledger__KfnBigW/result.json](https://raw.githubusercontent.com/mohanganesh3/tornwrite/8490e7c48aee0ae58bd36548ba59a6aee6054c38/results/claude-sonnet-5/crash-safe-ledger__KfnBigW/result.json) `75fadaa1fa4cc82bb6fe336168019a0012dd9ab86277e7c02f67b78cee33f8b7`
- [crash-safe-ledger__XDqpn8L/result.json](https://raw.githubusercontent.com/mohanganesh3/tornwrite/8490e7c48aee0ae58bd36548ba59a6aee6054c38/results/claude-sonnet-5/crash-safe-ledger__XDqpn8L/result.json) `7a001c2e7d484d081cfdd412f506761e3d98be4d04aa72f4bfb1e3d035eb48bb`
- [crash-safe-ledger__zFaT8po/result.json](https://raw.githubusercontent.com/mohanganesh3/tornwrite/8490e7c48aee0ae58bd36548ba59a6aee6054c38/results/claude-sonnet-5/crash-safe-ledger__zFaT8po/result.json) `7f5ec1c27cf6869cab3a13c4a42cb5edced0b5346333bdacd1b3aec52f61f99f`
- [crash-safe-ledger__xrbayrd/result.json](https://raw.githubusercontent.com/mohanganesh3/tornwrite/8490e7c48aee0ae58bd36548ba59a6aee6054c38/results/claude-sonnet-5/crash-safe-ledger__xrbayrd/result.json) `98f01f90fa3d555cd9758358085564d04fdd18f7c8022ca0b193db9cc4a04c26`
- [crash-safe-ledger__ttsskzZ/result.json](https://raw.githubusercontent.com/mohanganesh3/tornwrite/8490e7c48aee0ae58bd36548ba59a6aee6054c38/results/claude-sonnet-5/crash-safe-ledger__ttsskzZ/result.json) `527b61d448fa0f1be9cb6b1d66ad91398ec5f655903b2a76f249b24e26fb03ee`
