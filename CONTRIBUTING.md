# Contributing

Run cargo test --locked before proposing changes. For changes to arithmetic, control flow, effects, or optimization, describe the policy in the specification and include a regression test. Preserve the left-to-right evaluation order and reproduce probabilistic cases using an explicit seed.

For quantitative claims, include the workload, host, toolchain and raw measurements. Use English for project files and commits. Never commit generated solver downloads, compiler toolchains, credentials, or unpublished third-party datasets.
